/*
 * Windows transport for libwayland-client.
 *
 * Windows AF_UNIX has no SCM_RIGHTS. Frames match the Smithay host:
 * magic, payload length, fd count, sender pid, sequence, payload, then
 * one u64 handle per fd. The receiver duplicates each handle from the
 * connected peer and never adopts the raw value. Data and acknowledgements
 * share one transmit queue.
 */

#ifdef _WIN32

#include "wayland-win32.h"

#include <errno.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#define WL_WIN_MAGIC 0x324E4157u
#define WL_WIN_HEADER 20
#define WL_WIN_MAX_PAYLOAD (1024u * 1024u)
#define WL_WIN_MAX_FDS 28
#define WL_WIN_MAX_CONNS 64
#define WL_WIN_HELD_MAX 256
#define WL_WIN_ACK_MS 5000

#define WL_WIN_TX_MAX (WL_WIN_HEADER + 4096 + WL_WIN_MAX_FDS * 8 + 64 * WL_WIN_HEADER)

struct wl_win_conn {
	int fd;
	unsigned char rx[WL_WIN_HEADER + WL_WIN_MAX_PAYLOAD + WL_WIN_MAX_FDS * 8];
	size_t rx_len;
	unsigned char tx[WL_WIN_TX_MAX];
	size_t tx_len;
	size_t tx_off;
	HANDLE held[WL_WIN_HELD_MAX];
	uint32_t held_seq[WL_WIN_HELD_MAX];
	DWORD held_tick[WL_WIN_HELD_MAX];
	int held_count;
	uint32_t next_seq;
	uint32_t peer;
	int frame_queued;
	int frame_written;
	int queued_payload;
	int queued_fds;
	uint32_t queued_seq;
	int poisoned;
	unsigned char pending[WL_WIN_MAX_PAYLOAD];
	size_t pending_len;
	size_t pending_off;
	int32_t pending_fds[WL_WIN_MAX_FDS];
	int pending_fd_count;
	int pending_fds_delivered;
};

static struct wl_win_conn conns[WL_WIN_MAX_CONNS];
static int winsock_ready;
static CRITICAL_SECTION held_lock;
static INIT_ONCE held_once = INIT_ONCE_STATIC_INIT;

/* The peer duplicates a sent handle and then acknowledges that frame.
 * The local copy stays open until that acknowledgement. A missing
 * acknowledgement fails the connection. It does not close the handle.
 */

static BOOL CALLBACK
init_held_lock(PINIT_ONCE once, PVOID param, PVOID *ctx)
{
	(void)once;
	(void)param;
	(void)ctx;
	InitializeCriticalSection(&held_lock);
	return TRUE;
}

static void
lock_held(void)
{
	InitOnceExecuteOnce(&held_once, init_held_lock, NULL, NULL);
	EnterCriticalSection(&held_lock);
}

static void
unlock_held(void)
{
	LeaveCriticalSection(&held_lock);
}

static void
set_errno_from_wsa(void)
{
	int err = WSAGetLastError();
	if (err == WSAEWOULDBLOCK || err == WSAEINPROGRESS)
		errno = EAGAIN;
	else if (err == WSAEINTR)
		errno = EINTR;
	else if (err == WSAECONNRESET || err == WSAECONNABORTED || err == WSAENOTCONN)
		errno = ECONNRESET;
	else
		errno = EIO;
}

int
wl_win_startup(void)
{
	WSADATA data;
	if (winsock_ready)
		return 0;
	if (WSAStartup(MAKEWORD(2, 2), &data) != 0) {
		errno = EIO;
		return -1;
	}
	winsock_ready = 1;
	return 0;
}

int
wl_win_handle_fits(uintptr_t handle)
{
	return handle != 0 && handle != (uintptr_t)INVALID_HANDLE_VALUE &&
	       handle <= 0x7fffffffu;
}

uintptr_t
wl_win_raw_fd(int fd)
{
	if (fd < 0)
		return 0;
	return (uintptr_t)(uint32_t)fd;
}

static int
socket_type_ok(int fd)
{
	int kind = 0;
	int len = sizeof kind;
	return getsockopt((SOCKET)wl_win_raw_fd(fd), SOL_SOCKET, SO_TYPE,
			  (char *)&kind, &len) == 0;
}

static struct wl_win_conn *
conn_for(int fd, int create)
{
	int i;
	int free_at = -1;
	for (i = 0; i < WL_WIN_MAX_CONNS; i++) {
		if (conns[i].fd == fd)
			return &conns[i];
		if (free_at < 0 && conns[i].fd == 0)
			free_at = i;
	}
	if (!create || free_at < 0)
		return NULL;
	memset(&conns[free_at], 0, sizeof conns[free_at]);
	conns[free_at].fd = fd;
	conns[free_at].next_seq = 1;
	return &conns[free_at];
}

static void
release_held_locked(struct wl_win_conn *conn)
{
	int i;
	for (i = 0; i < conn->held_count; i++) {
		if (conn->held[i])
			CloseHandle(conn->held[i]);
		conn->held[i] = NULL;
		conn->held_seq[i] = 0;
		conn->held_tick[i] = 0;
	}
	conn->held_count = 0;
}

static void
release_held(struct wl_win_conn *conn)
{
	lock_held();
	release_held_locked(conn);
	unlock_held();
}

static void
release_acked_locked(struct wl_win_conn *conn, uint32_t seq)
{
	int i = 0;
	while (i < conn->held_count) {
		if (conn->held_seq[i] != seq) {
			i++;
			continue;
		}
		if (conn->held[i])
			CloseHandle(conn->held[i]);
		conn->held_count--;
		conn->held[i] = conn->held[conn->held_count];
		conn->held_seq[i] = conn->held_seq[conn->held_count];
		conn->held_tick[i] = conn->held_tick[conn->held_count];
		conn->held[conn->held_count] = NULL;
		conn->held_seq[conn->held_count] = 0;
		conn->held_tick[conn->held_count] = 0;
	}
}

static int
ack_overdue_locked(struct wl_win_conn *conn)
{
	DWORD now = GetTickCount();
	int i;
	for (i = 0; i < conn->held_count; i++) {
		if (conn->held_tick[i] != 0 && now - conn->held_tick[i] >= WL_WIN_ACK_MS)
			return 1;
	}
	return 0;
}

static void
stamp_held_locked(struct wl_win_conn *conn, uint32_t seq)
{
	DWORD now = GetTickCount();
	int i;
	for (i = 0; i < conn->held_count; i++) {
		if (conn->held_seq[i] == seq && conn->held_tick[i] == 0)
			conn->held_tick[i] = now ? now : 1;
	}
}

static void
drop_pending_fds(struct wl_win_conn *conn);
static uint32_t peer_pid(int fd);

static void
poison_conn_locked(struct wl_win_conn *conn)
{
	if (conn->poisoned)
		return;
	conn->poisoned = 1;
	shutdown((SOCKET)wl_win_raw_fd(conn->fd), SD_BOTH);
	release_held_locked(conn);
	drop_pending_fds(conn);
	conn->tx_len = 0;
	conn->tx_off = 0;
	conn->frame_queued = 0;
	conn->frame_written = 0;
}

static int
recorded_peer(struct wl_win_conn *conn)
{
	uint32_t peer = peer_pid(conn->fd);
	if (peer == 0) {
		errno = EPERM;
		return -1;
	}
	if (conn->peer != 0 && conn->peer != peer) {
		errno = EPERM;
		return -1;
	}
	conn->peer = peer;
	return 0;
}

static int
seq_outstanding_locked(struct wl_win_conn *conn, uint32_t seq)
{
	int i;
	for (i = 0; i < conn->held_count; i++) {
		if (conn->held_seq[i] == seq && conn->held_tick[i] != 0)
			return 1;
	}
	return 0;
}

int
wl_win_socket(void)
{
	SOCKET sock;
	if (wl_win_startup() < 0)
		return -1;
	sock = WSASocketW(AF_UNIX, SOCK_STREAM, 0, NULL, 0, WSA_FLAG_OVERLAPPED);
	if (sock == INVALID_SOCKET) {
		set_errno_from_wsa();
		return -1;
	}
	if (!wl_win_handle_fits((uintptr_t)sock)) {
		closesocket(sock);
		errno = EMFILE;
		return -1;
	}
	lock_held();
	if (!conn_for((int)sock, 1)) {
		unlock_held();
		closesocket(sock);
		errno = EMFILE;
		return -1;
	}
	unlock_held();
	return (int)sock;
}

int
wl_win_set_nonblock(int fd)
{
	u_long mode = 1;
	if (ioctlsocket((SOCKET)wl_win_raw_fd(fd), FIONBIO, &mode) != 0) {
		set_errno_from_wsa();
		return -1;
	}
	return 0;
}

int
wl_win_close(int fd)
{
	struct wl_win_conn *conn;
	if (fd < 0) {
		errno = EBADF;
		return -1;
	}
	lock_held();
	conn = conn_for(fd, 0);
	if (conn || socket_type_ok(fd)) {
		if (conn) {
			poison_conn_locked(conn);
			memset(conn, 0, sizeof *conn);
		}
		unlock_held();
		if (closesocket((SOCKET)wl_win_raw_fd(fd)) != 0) {
			set_errno_from_wsa();
			return -1;
		}
		return 0;
	}
	unlock_held();
	if (!CloseHandle((HANDLE)wl_win_raw_fd(fd))) {
		errno = EBADF;
		return -1;
	}
	return 0;
}

static int flush_tx(struct wl_win_conn *conn);
static void note_frame_written(struct wl_win_conn *conn);

int
wl_win_poll(struct pollfd *fds, unsigned long nfds, int timeout)
{
	WSAPOLLFD stack[8];
	WSAPOLLFD *pfds = stack;
	unsigned long i;
	int rc;
	lock_held();
	for (i = 0; i < WL_WIN_MAX_CONNS; i++) {
		if (conns[i].fd != 0 && !conns[i].poisoned && conns[i].tx_off < conns[i].tx_len) {
			if (flush_tx(&conns[i]) == 0)
				note_frame_written(&conns[i]);
		}
	}
	unlock_held();
	if (nfds > 8) {
		pfds = calloc(nfds, sizeof *pfds);
		if (!pfds) {
			errno = ENOMEM;
			return -1;
		}
	}
	for (i = 0; i < nfds; i++) {
		pfds[i].fd = (SOCKET)wl_win_raw_fd((int)fds[i].fd);
		pfds[i].events = 0;
		pfds[i].revents = 0;
		if (fds[i].events & POLLIN)
			pfds[i].events |= POLLRDNORM;
		if (fds[i].events & POLLOUT)
			pfds[i].events |= POLLWRNORM;
	}
	rc = WSAPoll(pfds, (ULONG)nfds, timeout);
	if (rc == SOCKET_ERROR) {
		set_errno_from_wsa();
		if (pfds != stack)
			free(pfds);
		return -1;
	}
	for (i = 0; i < nfds; i++) {
		fds[i].revents = 0;
		if (pfds[i].revents & (POLLRDNORM | POLLIN))
			fds[i].revents |= POLLIN;
		if (pfds[i].revents & POLLWRNORM)
			fds[i].revents |= POLLOUT;
		if (pfds[i].revents & POLLERR)
			fds[i].revents |= POLLERR;
		if (pfds[i].revents & POLLHUP)
			fds[i].revents |= POLLHUP;
		if (pfds[i].revents & POLLNVAL)
			fds[i].revents |= POLLNVAL;
	}
	if (pfds != stack)
		free(pfds);
	return rc;
}

int
wl_win_ppoll(struct pollfd *fds, unsigned long nfds, const struct timespec *timeout, const void *sigmask)
{
	int ms = -1;
	if (sigmask != NULL) {
		errno = ENOSYS;
		return -1;
	}
	if (timeout) {
		long long total = (long long)timeout->tv_sec * 1000LL + timeout->tv_nsec / 1000000L;
		if (timeout->tv_nsec % 1000000L)
			total += 1;
		if (total < 0)
			total = 0;
		if (total > 2147483647LL)
			total = 2147483647LL;
		ms = (int)total;
	}
	return wl_win_poll(fds, nfds, ms);
}

static uint32_t
peer_pid(int fd)
{
	DWORD pid = 0;
	DWORD returned = 0;
	/* SIO_AF_UNIX_GETPEERPID */
	if (WSAIoctl((SOCKET)wl_win_raw_fd(fd), SIO_AF_UNIX_GETPEERPID,
		     NULL, 0, &pid, sizeof pid, &returned, NULL, NULL) != 0)
		return 0;
	return pid;
}

static int
dup_from_pid(uint32_t pid, uint64_t raw, int32_t *out)
{
	HANDLE process;
	HANDLE copied = NULL;
	if (pid == 0 || raw == 0 || raw == UINT64_MAX) {
		errno = EPERM;
		return -1;
	}
	process = OpenProcess(PROCESS_DUP_HANDLE, FALSE, pid);
	if (!process) {
		errno = EPERM;
		return -1;
	}
	if (!DuplicateHandle(process, (HANDLE)(uintptr_t)raw, GetCurrentProcess(),
			     &copied, 0, FALSE, DUPLICATE_SAME_ACCESS)) {
		CloseHandle(process);
		errno = EPERM;
		return -1;
	}
	CloseHandle(process);
	if (!wl_win_handle_fits((uintptr_t)copied)) {
		CloseHandle(copied);
		errno = EMFILE;
		return -1;
	}
	*out = (int32_t)(uintptr_t)copied;
	return 0;
}

static void
compact_tx(struct wl_win_conn *conn)
{
	if (conn->tx_off == 0)
		return;
	if (conn->tx_off < conn->tx_len)
		memmove(conn->tx, conn->tx + conn->tx_off, conn->tx_len - conn->tx_off);
	conn->tx_len -= conn->tx_off;
	conn->tx_off = 0;
}

static int
flush_tx(struct wl_win_conn *conn)
{
	while (conn->tx_off < conn->tx_len) {
		int n = send((SOCKET)wl_win_raw_fd(conn->fd),
			     (const char *)conn->tx + conn->tx_off,
			     (int)(conn->tx_len - conn->tx_off), 0);
		if (n == SOCKET_ERROR) {
			set_errno_from_wsa();
			if (errno != EAGAIN)
				poison_conn_locked(conn);
			return -1;
		}
		if (n == 0) {
			poison_conn_locked(conn);
			errno = ECONNRESET;
			return -1;
		}
		conn->tx_off += (size_t)n;
	}
	conn->tx_len = 0;
	conn->tx_off = 0;
	return 0;
}

static void
note_frame_written(struct wl_win_conn *conn)
{
	if (conn->frame_queued && !conn->frame_written && conn->tx_off >= conn->tx_len) {
		conn->frame_written = 1;
		if (conn->queued_fds > 0)
			stamp_held_locked(conn, conn->queued_seq);
	}
}

static int
finish_queued_frame(struct wl_win_conn *conn)
{
	int payload;
	note_frame_written(conn);
	payload = conn->queued_payload;
	conn->frame_queued = 0;
	conn->frame_written = 0;
	conn->queued_payload = 0;
	conn->queued_fds = 0;
	conn->queued_seq = 0;
	return payload;
}

static int drain_acks(struct wl_win_conn *conn);

static int
fail_if_overdue(struct wl_win_conn *conn)
{
	if (!ack_overdue_locked(conn))
		return 0;
	poison_conn_locked(conn);
	errno = ETIMEDOUT;
	return -1;
}

static int
queue_ack(struct wl_win_conn *conn, uint32_t seq)
{
	uint32_t magic = WL_WIN_MAGIC;
	uint32_t zero = 0;
	uint32_t pid = GetCurrentProcessId();
	size_t off;
	compact_tx(conn);
	if (conn->tx_len + WL_WIN_HEADER > sizeof conn->tx) {
		errno = EAGAIN;
		return -1;
	}
	off = conn->tx_len;
	memcpy(conn->tx + off, &magic, 4); off += 4;
	memcpy(conn->tx + off, &zero, 4); off += 4;
	memcpy(conn->tx + off, &zero, 4); off += 4;
	memcpy(conn->tx + off, &pid, 4); off += 4;
	memcpy(conn->tx + off, &seq, 4); off += 4;
	conn->tx_len = off;
	return 0;
}

int
wl_win_send(int fd, const void *bytes, size_t len, const int32_t *fds, int fd_count)
{
	struct wl_win_conn *conn;
	uint32_t magic = WL_WIN_MAGIC;
	uint32_t payload = (uint32_t)len;
	uint32_t count = (uint32_t)fd_count;
	uint32_t pid = GetCurrentProcessId();
	uint32_t seq;
	int i;
	int held_start;
	int rc;
	size_t off;

	lock_held();
	conn = conn_for(fd, 1);
	if (!conn) {
		unlock_held();
		errno = EMFILE;
		return -1;
	}
	if (conn->poisoned) {
		unlock_held();
		errno = ECONNRESET;
		return -1;
	}
	if (fail_if_overdue(conn) < 0) {
		unlock_held();
		return -1;
	}
	if (flush_tx(conn) < 0 && errno != EAGAIN) {
		unlock_held();
		return -1;
	}
	note_frame_written(conn);
	if (conn->frame_queued) {
		if (conn->tx_off < conn->tx_len) {
			unlock_held();
			errno = EAGAIN;
			return -1;
		}
		rc = finish_queued_frame(conn);
		unlock_held();
		return rc;
	}
	if (conn->tx_off < conn->tx_len) {
		unlock_held();
		errno = EAGAIN;
		return -1;
	}
	if (!bytes || len == 0 || len > 4096 || fd_count < 0 || fd_count > WL_WIN_MAX_FDS) {
		unlock_held();
		errno = EINVAL;
		return -1;
	}
	if (conn->held_count + fd_count > WL_WIN_HELD_MAX) {
		unlock_held();
		errno = ENOBUFS;
		return -1;
	}
	if (recorded_peer(conn) < 0) {
		poison_conn_locked(conn);
		unlock_held();
		return -1;
	}

	seq = conn->next_seq++;
	if (conn->next_seq == 0)
		conn->next_seq = 1;
	held_start = conn->held_count;
	off = 0;
	memcpy(conn->tx + off, &magic, 4); off += 4;
	memcpy(conn->tx + off, &payload, 4); off += 4;
	memcpy(conn->tx + off, &count, 4); off += 4;
	memcpy(conn->tx + off, &pid, 4); off += 4;
	memcpy(conn->tx + off, &seq, 4); off += 4;
	memcpy(conn->tx + off, bytes, len); off += len;
	for (i = 0; i < fd_count; i++) {
		HANDLE held = NULL;
		uint64_t raw;
		if (!DuplicateHandle(GetCurrentProcess(),
				     (HANDLE)wl_win_raw_fd(fds[i]),
				     GetCurrentProcess(), &held, 0, FALSE,
				     DUPLICATE_SAME_ACCESS)) {
			while (conn->held_count > held_start) {
				conn->held_count--;
				if (conn->held[conn->held_count])
					CloseHandle(conn->held[conn->held_count]);
				conn->held[conn->held_count] = NULL;
				conn->held_seq[conn->held_count] = 0;
				conn->held_tick[conn->held_count] = 0;
			}
			conn->tx_len = 0;
			conn->tx_off = 0;
			unlock_held();
			errno = EBADF;
			return -1;
		}
		conn->held[conn->held_count] = held;
		conn->held_seq[conn->held_count] = seq;
		conn->held_tick[conn->held_count] = 0;
		conn->held_count++;
		raw = (uint64_t)(uintptr_t)held;
		memcpy(conn->tx + off, &raw, 8);
		off += 8;
	}
	conn->tx_len = off;
	conn->tx_off = 0;
	conn->frame_queued = 1;
	conn->frame_written = 0;
	conn->queued_payload = (int)len;
	conn->queued_fds = fd_count;
	conn->queued_seq = seq;
	if (flush_tx(conn) < 0) {
		if (errno == EAGAIN) {
			unlock_held();
			return -1;
		}
		unlock_held();
		return -1;
	}
	rc = finish_queued_frame(conn);
	unlock_held();
	return rc;
}

static int
fill_rx(struct wl_win_conn *conn)
{
	int n;
	if (conn->rx_len >= sizeof conn->rx) {
		errno = EOVERFLOW;
		return -1;
	}
	n = recv((SOCKET)wl_win_raw_fd(conn->fd),
		 (char *)conn->rx + conn->rx_len,
		 (int)(sizeof conn->rx - conn->rx_len), 0);
	if (n == 0)
		return 0;
	if (n == SOCKET_ERROR) {
		set_errno_from_wsa();
		return -1;
	}
	conn->rx_len += (size_t)n;
	return 1;
}

static int
frame_header(struct wl_win_conn *conn, uint32_t *magic, uint32_t *payload,
	     uint32_t *count, uint32_t *pid, uint32_t *seq, size_t *frame_len)
{
	if (conn->rx_len < WL_WIN_HEADER)
		return 0;
	memcpy(magic, conn->rx + 0, 4);
	memcpy(payload, conn->rx + 4, 4);
	memcpy(count, conn->rx + 8, 4);
	memcpy(pid, conn->rx + 12, 4);
	memcpy(seq, conn->rx + 16, 4);
	if (*magic != WL_WIN_MAGIC || *seq == 0 || *payload > WL_WIN_MAX_PAYLOAD ||
	    *count > WL_WIN_MAX_FDS) {
		errno = EPROTO;
		return -1;
	}
	if (*payload == 0) {
		if (*count != 0) {
			errno = EPROTO;
			return -1;
		}
		*frame_len = WL_WIN_HEADER;
		return 1;
	}
	*frame_len = WL_WIN_HEADER + *payload + *count * 8u;
	return 1;
}

static void
drop_pending_fds(struct wl_win_conn *conn)
{
	int i;
	for (i = 0; i < conn->pending_fd_count; i++) {
		if (conn->pending_fds[i] >= 0)
			CloseHandle((HANDLE)wl_win_raw_fd(conn->pending_fds[i]));
		conn->pending_fds[i] = -1;
	}
	conn->pending_fd_count = 0;
}

static int
drain_acks(struct wl_win_conn *conn)
{
	size_t off = 0;

	while (conn->rx_len - off >= WL_WIN_HEADER) {
		uint32_t magic, payload, count, pid, seq;
		size_t frame_len;
		memcpy(&magic, conn->rx + off + 0, 4);
		memcpy(&payload, conn->rx + off + 4, 4);
		memcpy(&count, conn->rx + off + 8, 4);
		memcpy(&pid, conn->rx + off + 12, 4);
		memcpy(&seq, conn->rx + off + 16, 4);
		if (magic != WL_WIN_MAGIC || seq == 0 || payload > WL_WIN_MAX_PAYLOAD ||
		    count > WL_WIN_MAX_FDS || (payload == 0 && count != 0)) {
			errno = EPROTO;
			return -1;
		}
		frame_len = payload == 0 ? WL_WIN_HEADER : WL_WIN_HEADER + payload + count * 8u;
		if (conn->rx_len - off < frame_len)
			break;
		if (payload == 0) {
			if (recorded_peer(conn) < 0 || pid != conn->peer) {
				errno = EPERM;
				return -1;
			}
			if (!seq_outstanding_locked(conn, seq)) {
				errno = EPROTO;
				return -1;
			}
			release_acked_locked(conn, seq);
			memmove(conn->rx + off, conn->rx + off + frame_len,
				conn->rx_len - off - frame_len);
			conn->rx_len -= frame_len;
			continue;
		}
		off += frame_len;
	}
	return 0;
}

static int
take_frame(struct wl_win_conn *conn)
{
	uint32_t magic, payload, count, pid, seq;
	uint32_t peer;
	size_t frame_len = 0;
	size_t handles_at;
	uint32_t i;
	int ready;

	if (conn->poisoned) {
		errno = ECONNRESET;
		return -1;
	}
	if (flush_tx(conn) < 0 && errno != EAGAIN)
		return -1;
	note_frame_written(conn);
	if (fail_if_overdue(conn) < 0)
		return -1;
	if (drain_acks(conn) < 0) {
		poison_conn_locked(conn);
		return -1;
	}
	while (conn->rx_len < WL_WIN_HEADER) {
		int filled = fill_rx(conn);
		if (filled == 0) {
			poison_conn_locked(conn);
			return 0;
		}
		if (filled < 0)
			return filled;
		if (drain_acks(conn) < 0) {
			poison_conn_locked(conn);
			return -1;
		}
	}
	ready = frame_header(conn, &magic, &payload, &count, &pid, &seq, &frame_len);
	if (ready < 0) {
		poison_conn_locked(conn);
		return -1;
	}
	if (payload == 0) {
		if (drain_acks(conn) < 0) {
			poison_conn_locked(conn);
			return -1;
		}
		errno = EAGAIN;
		return -1;
	}
	while (conn->rx_len < frame_len) {
		int filled = fill_rx(conn);
		if (filled == 0) {
			poison_conn_locked(conn);
			return 0;
		}
		if (filled < 0)
			return filled;
	}
	if (recorded_peer(conn) < 0 || pid != conn->peer) {
		poison_conn_locked(conn);
		errno = EPERM;
		return -1;
	}
	peer = conn->peer;
	handles_at = WL_WIN_HEADER + payload;
	drop_pending_fds(conn);
	for (i = 0; i < count; i++) {
		uint64_t raw;
		memcpy(&raw, conn->rx + handles_at + i * 8u, 8);
		if (dup_from_pid(peer, raw, &conn->pending_fds[i]) < 0) {
			drop_pending_fds(conn);
			poison_conn_locked(conn);
			return -1;
		}
		conn->pending_fd_count++;
	}
	if (count > 0 && queue_ack(conn, seq) < 0) {
		drop_pending_fds(conn);
		return -1;
	}
	if (count > 0 && flush_tx(conn) < 0 && errno != EAGAIN) {
		drop_pending_fds(conn);
		return -1;
	}
	memcpy(conn->pending, conn->rx + WL_WIN_HEADER, payload);
	conn->pending_len = payload;
	conn->pending_off = 0;
	conn->pending_fds_delivered = 0;
	memmove(conn->rx, conn->rx + frame_len, conn->rx_len - frame_len);
	conn->rx_len -= frame_len;
	return 1;
}

int
wl_win_recv(int fd, void *bytes, size_t len, int32_t *fds, int max_fds, int *fd_count)
{
	struct wl_win_conn *conn;
	size_t copy;
	int i;
	int rc;

	*fd_count = 0;
	lock_held();
	conn = conn_for(fd, 1);
	if (!conn || !bytes || len == 0) {
		unlock_held();
		errno = EINVAL;
		return -1;
	}
	if (conn->pending_off >= conn->pending_len) {
		int taken = take_frame(conn);
		if (taken <= 0) {
			unlock_held();
			return taken;
		}
	}
	copy = conn->pending_len - conn->pending_off;
	if (copy > len)
		copy = len;
	memcpy(bytes, conn->pending + conn->pending_off, copy);
	conn->pending_off += copy;
	if (!conn->pending_fds_delivered) {
		if (conn->pending_fd_count > max_fds) {
			drop_pending_fds(conn);
			poison_conn_locked(conn);
			unlock_held();
			errno = EOVERFLOW;
			return -1;
		}
		for (i = 0; i < conn->pending_fd_count; i++)
			fds[i] = conn->pending_fds[i];
		*fd_count = conn->pending_fd_count;
		conn->pending_fds_delivered = 1;
	}
	rc = (int)copy;
	unlock_held();
	return rc;
}

#endif /* _WIN32 */
