/*
 * C peer for the Windows Wayland frame tests. Uses the client transport in
 * third_party/wayland/src/wayland-win32.c.
 */

#include "wayland-win32.h"

#include <errno.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static int
connect_peer(const char *path)
{
	SOCKET sock;
	struct sockaddr_un addr;
	if (wl_win_startup() < 0)
		return -1;
	sock = WSASocketW(AF_UNIX, SOCK_STREAM, 0, NULL, 0, WSA_FLAG_OVERLAPPED);
	if (sock == INVALID_SOCKET)
		return -1;
	memset(&addr, 0, sizeof addr);
	addr.sun_family = AF_UNIX;
	strncpy(addr.sun_path, path, sizeof addr.sun_path - 1);
	if (connect(sock, (struct sockaddr *)&addr, sizeof addr) != 0) {
		closesocket(sock);
		return -1;
	}
	if (!wl_win_handle_fits((uintptr_t)sock)) {
		closesocket(sock);
		return -1;
	}
	return (int)sock;
}

static int
recv_payload(int fd, char *buf, size_t len, int32_t *fds, int *fd_count)
{
	DWORD start = GetTickCount();
	for (;;) {
		int n = wl_win_recv(fd, buf, len, fds, 4, fd_count);
		if (n >= 0)
			return n;
		if (errno != EAGAIN)
			return -1;
		if (GetTickCount() - start > 8000) {
			errno = ETIMEDOUT;
			return -1;
		}
		Sleep(10);
	}
}

static int
read_handle(int32_t fd, char *out, DWORD cap, DWORD *got)
{
	HANDLE handle = (HANDLE)wl_win_raw_fd(fd);
	if (SetFilePointer(handle, 0, NULL, FILE_BEGIN) == INVALID_SET_FILE_POINTER &&
	    GetLastError() != NO_ERROR)
		return -1;
	return ReadFile(handle, out, cap, got, NULL) ? 0 : -1;
}

int
main(int argc, char **argv)
{
	int fd;
	char buf[64];
	int32_t fds[4];
	int fd_count = 0;
	int n;
	DWORD got = 0;

	if (argc < 3) {
		fprintf(stderr, "usage: windows_c_peer MODE PATH [FILE]\n");
		return 2;
	}
	fd = connect_peer(argv[2]);
	if (fd < 0) {
		fprintf(stderr, "connect failed\n");
		return 1;
	}
	if (wl_win_set_nonblock(fd) < 0)
		return 1;

	if (strcmp(argv[1], "recv-delay") == 0) {
		Sleep(450);
		n = recv_payload(fd, buf, sizeof buf, fds, &fd_count);
		if (n <= 0 || fd_count != 1) {
			fprintf(stderr, "recv-delay failed n=%d fds=%d errno=%d\n", n, fd_count, errno);
			return 1;
		}
		if (read_handle(fds[0], buf, sizeof buf, &got) < 0 || got == 0) {
			fprintf(stderr, "handle read failed\n");
			return 1;
		}
		fwrite(buf, 1, got, stdout);
		fflush(stdout);
		wl_win_close(fds[0]);
		wl_win_close(fd);
		return 0;
	}

	if (strcmp(argv[1], "bidir") == 0) {
		HANDLE file;
		int32_t handle;
		if (argc < 4)
			return 2;
		file = CreateFileA(argv[3], GENERIC_READ | GENERIC_WRITE, 0, NULL,
				   OPEN_EXISTING, FILE_ATTRIBUTE_NORMAL, NULL);
		if (file == INVALID_HANDLE_VALUE || !wl_win_handle_fits((uintptr_t)file))
			return 1;
		handle = (int32_t)(uintptr_t)file;
		if (wl_win_send(fd, "cfd", 3, &handle, 1) < 0) {
			fprintf(stderr, "bidir send failed errno=%d\n", errno);
			return 1;
		}
		wl_win_close(handle);
		n = recv_payload(fd, buf, sizeof buf, fds, &fd_count);
		if (n <= 0 || fd_count != 1) {
			fprintf(stderr, "bidir recv failed n=%d fds=%d errno=%d\n", n, fd_count, errno);
			return 1;
		}
		if (read_handle(fds[0], buf, sizeof buf, &got) < 0 || got == 0)
			return 1;
		fwrite(buf, 1, got, stdout);
		fflush(stdout);
		wl_win_close(fds[0]);
		wl_win_close(fd);
		return 0;
	}

	if (strcmp(argv[1], "send-delay") == 0) {
		HANDLE file;
		int32_t handle;
		DWORD start;
		if (argc < 4)
			return 2;
		Sleep(450);
		file = CreateFileA(argv[3], GENERIC_READ | GENERIC_WRITE, 0, NULL,
				   OPEN_EXISTING, FILE_ATTRIBUTE_NORMAL, NULL);
		if (file == INVALID_HANDLE_VALUE || !wl_win_handle_fits((uintptr_t)file)) {
			fprintf(stderr, "open failed\n");
			return 1;
		}
		handle = (int32_t)(uintptr_t)file;
		if (wl_win_send(fd, "cfd", 3, &handle, 1) < 0) {
			fprintf(stderr, "send-delay failed errno=%d\n", errno);
			return 1;
		}
		wl_win_close(handle);
		start = GetTickCount();
		while (GetTickCount() - start < 2000) {
			fd_count = 0;
			n = wl_win_recv(fd, buf, sizeof buf, fds, 4, &fd_count);
			if (n < 0 && errno != EAGAIN)
				break;
			Sleep(10);
		}
		wl_win_close(fd);
		return 0;
	}

	fprintf(stderr, "unknown mode\n");
	return 2;
}
