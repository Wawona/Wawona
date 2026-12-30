/* Handle-width checks for the Windows Wayland fd representation.
 * A Wayland fd is a signed 32-bit int. Negative values are rejected.
 * Handles above 0x7fffffff are rejected at creation and are never truncated
 * into that int.
 */
#include <stdio.h>
#include <stdint.h>
#include <errno.h>
#include <winsock2.h>
#include <windows.h>
#include "wayland-win32.h"
#include "wayland-os.h"

static int failures;

static void
expect(int cond, const char *what)
{
	if (!cond) {
		fprintf(stderr, "FAIL %s\n", what);
		failures++;
	} else {
		printf("PASS %s\n", what);
	}
}

int
main(void)
{
	HANDLE file;
	uintptr_t high = 0x80000000ull;
	uintptr_t wide = 0x100000001ull;

	expect(wl_win_raw_fd(-1) == 0, "negative fd widens to 0");
	expect(wl_win_raw_fd(-2) == 0, "minus two widens to 0");
	expect(wl_win_raw_fd(0) == 0, "zero stays zero");
	expect(wl_win_raw_fd(0x7fffffff) == 0x7fffffffu, "max signed fd widens without truncation");
	expect(!wl_win_handle_fits(0), "zero handle does not fit");
	expect(!wl_win_handle_fits((uintptr_t)INVALID_HANDLE_VALUE), "invalid handle does not fit");
	expect(!wl_win_handle_fits(high), "handle 0x80000000 does not fit a signed fd");
	expect(!wl_win_handle_fits(wide), "handle 0x100000001 does not fit a signed fd");
	expect(wl_win_handle_fits(0x7fffffffu), "handle 0x7fffffff fits");

	errno = 0;
	expect(wl_win_close(-1) == -1 && errno == EBADF, "close of negative fd fails with EBADF");

	errno = 0;
	expect(wl_os_dupfd_cloexec(-1, 0) == -1 && errno == EBADF, "dup of negative fd fails with EBADF");

	file = CreateFileA("NUL", GENERIC_READ, FILE_SHARE_READ | FILE_SHARE_WRITE,
			   NULL, OPEN_EXISTING, 0, NULL);
	expect(file != INVALID_HANDLE_VALUE, "open NUL");
	if (file != INVALID_HANDLE_VALUE && wl_win_handle_fits((uintptr_t)file)) {
		int fd = (int)(uintptr_t)file;
		int dup = wl_os_dupfd_cloexec(fd, 0);
		expect(dup >= 0, "dup of a fitting handle succeeds");
		if (dup >= 0)
			expect(wl_win_close(dup) == 0, "close of duplicated handle succeeds");
		expect(wl_win_close(fd) == 0, "close of original handle succeeds");
		errno = 0;
		expect(wl_win_close(fd) == -1, "second close of the same handle fails");
	} else if (file != INVALID_HANDLE_VALUE) {
		CloseHandle(file);
		expect(0, "NUL handle unexpectedly above 0x7fffffff");
	}

	if (failures) {
		fprintf(stderr, "%d failures\n", failures);
		return 1;
	}
	printf("all handle checks passed\n");
	return 0;
}
