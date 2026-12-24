/*
 * Windows socket and handle helpers for the Wayland client library.
 * A Wayland fd is a Winsock SOCKET or a kernel HANDLE stored in an int.
 */

#ifndef WAYLAND_WIN32_H
#define WAYLAND_WIN32_H

#include <stddef.h>
#include <stdint.h>
#include <sys/types.h>

#ifndef _UID_T_
typedef unsigned int uid_t;
#endif
#ifndef _GID_T_
typedef unsigned int gid_t;
#endif

#ifdef _WIN32

#ifndef WIN32_LEAN_AND_MEAN
#define WIN32_LEAN_AND_MEAN
#endif
#include <winsock2.h>
#include <windows.h>
#include <afunix.h>

#ifndef AF_LOCAL
#define AF_LOCAL AF_UNIX
#endif
#ifndef PF_LOCAL
#define PF_LOCAL AF_UNIX
#endif

#ifndef socklen_t
typedef int socklen_t;
#endif

struct iovec {
	void *iov_base;
	size_t iov_len;
};

struct msghdr {
	void *msg_name;
	socklen_t msg_namelen;
	struct iovec *msg_iov;
	size_t msg_iovlen;
	void *msg_control;
	size_t msg_controllen;
	int msg_flags;
};

int wl_win_startup(void);
int wl_win_socket(void);
int wl_win_close(int fd);
int wl_win_poll(struct pollfd *fds, unsigned long nfds, int timeout);
#define poll(fds, nfds, timeout) wl_win_poll((fds), (nfds), (timeout))
struct timespec;
int wl_win_ppoll(struct pollfd *fds, unsigned long nfds, const struct timespec *timeout, const void *sigmask);
#define ppoll(fds, nfds, timeout, sigmask) wl_win_ppoll((fds), (nfds), (timeout), (sigmask))
#define close wl_win_close
int wl_win_set_nonblock(int fd);
int wl_win_handle_fits(uintptr_t handle);
/* Widen a Wayland fd to a Windows HANDLE or SOCKET. Negative fds return 0. */
uintptr_t wl_win_raw_fd(int fd);

/* Send one Wayland frame. Holds duplicates of fds until the peer
 * acknowledges that it copied them, then closes those duplicates.
 * A missing acknowledgement fails the connection.
 * Returns the payload length, or -1 with errno set.
 */
int wl_win_send(int fd, const void *bytes, size_t len, const int32_t *fds, int fd_count);

/* Receive one Wayland frame into bytes. Returns the payload length, 0 on EOF,
 * or -1 with errno set. fds receives duplicated handles owned by the caller.
 */
int wl_win_recv(int fd, void *bytes, size_t len, int32_t *fds, int max_fds, int *fd_count);

#endif /* _WIN32 */

#endif
