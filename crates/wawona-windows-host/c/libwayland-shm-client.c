/*
 * C Wayland client built against the Windows libwayland port.
 * This is not the Rust lab client.
 */

#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <stdint.h>

#include <wayland-client.h>
#include "xdg-shell-client-protocol.h"

#include <windows.h>
#ifdef interface
#undef interface
#endif

#define WIDTH 640
#define HEIGHT 480

struct client {
	struct wl_compositor *compositor;
	struct wl_shm *shm;
	struct xdg_wm_base *wm_base;
	struct wl_surface *surface;
	struct xdg_surface *xdg_surface;
	struct xdg_toplevel *toplevel;
	struct wl_buffer *buffer;
	HANDLE file;
	void *pixels;
	int configured;
	int frames;
	int closed;
};

static void
wm_base_ping(void *data, struct xdg_wm_base *wm_base, uint32_t serial)
{
	(void)data;
	xdg_wm_base_pong(wm_base, serial);
}

static const struct xdg_wm_base_listener wm_base_listener = {
	wm_base_ping,
};

static void
xdg_surface_configure(void *data, struct xdg_surface *xdg_surface, uint32_t serial)
{
	struct client *client = data;
	xdg_surface_ack_configure(xdg_surface, serial);
	client->configured = 1;
}

static const struct xdg_surface_listener xdg_surface_listener = {
	xdg_surface_configure,
};

static void
toplevel_configure(void *data, struct xdg_toplevel *toplevel,
		   int32_t width, int32_t height, struct wl_array *states)
{
	(void)data;
	(void)toplevel;
	(void)width;
	(void)height;
	(void)states;
}

static void
toplevel_close(void *data, struct xdg_toplevel *toplevel)
{
	struct client *client = data;
	(void)toplevel;
	client->closed = 1;
}

static const struct xdg_toplevel_listener toplevel_listener = {
	toplevel_configure,
	toplevel_close,
};

static void
registry_global(void *data, struct wl_registry *registry, uint32_t name,
		const char *interface, uint32_t version)
{
	struct client *client = data;
	(void)version;
	if (strcmp(interface, wl_compositor_interface.name) == 0)
		client->compositor = wl_registry_bind(registry, name, &wl_compositor_interface, 4);
	else if (strcmp(interface, wl_shm_interface.name) == 0)
		client->shm = wl_registry_bind(registry, name, &wl_shm_interface, 1);
	else if (strcmp(interface, xdg_wm_base_interface.name) == 0) {
		client->wm_base = wl_registry_bind(registry, name, &xdg_wm_base_interface, 1);
		xdg_wm_base_add_listener(client->wm_base, &wm_base_listener, client);
	}
}

static void
registry_remove(void *data, struct wl_registry *registry, uint32_t name)
{
	(void)data;
	(void)registry;
	(void)name;
}

static const struct wl_registry_listener registry_listener = {
	registry_global,
	registry_remove,
};

static int
create_buffer(struct client *client)
{
	char dir[MAX_PATH];
	char path[MAX_PATH];
	DWORD n;
	HANDLE mapping;
	struct wl_shm_pool *pool;
	uint32_t *pixels;
	int x, y;
	uintptr_t handle;

	n = GetTempPathA(MAX_PATH, dir);
	if (n == 0 || n >= MAX_PATH)
		return -1;
	if (GetTempFileNameA(dir, "wlc", 0, path) == 0)
		return -1;
	client->file = CreateFileA(path, GENERIC_READ | GENERIC_WRITE,
				   FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
				   NULL, OPEN_EXISTING,
				   FILE_ATTRIBUTE_TEMPORARY | FILE_FLAG_DELETE_ON_CLOSE, NULL);
	if (client->file == INVALID_HANDLE_VALUE)
		return -1;
	handle = (uintptr_t)client->file;
	if (handle > 0x7fffffffu) {
		fprintf(stderr, "libwayland-shm-client: file handle does not fit in a Wayland fd\n");
		return -1;
	}
	mapping = CreateFileMappingA(client->file, NULL, PAGE_READWRITE, 0, WIDTH * HEIGHT * 4, NULL);
	if (!mapping)
		return -1;
	client->pixels = MapViewOfFile(mapping, FILE_MAP_WRITE, 0, 0, WIDTH * HEIGHT * 4);
	CloseHandle(mapping);
	if (!client->pixels)
		return -1;
	pixels = client->pixels;
	for (y = 0; y < HEIGHT; y++) {
		for (x = 0; x < WIDTH; x++) {
			uint32_t color = 0xff1d4e89;
			if (y < 48)
				color = 0xffe09f3e;
			pixels[y * WIDTH + x] = color;
		}
	}
	pool = wl_shm_create_pool(client->shm, (int32_t)handle, WIDTH * HEIGHT * 4);
	client->buffer = wl_shm_pool_create_buffer(pool, 0, WIDTH, HEIGHT, WIDTH * 4, WL_SHM_FORMAT_XRGB8888);
	wl_shm_pool_destroy(pool);
	return 0;
}

int
main(void)
{
	struct wl_display *display;
	struct wl_registry *registry;
	struct client client;
	int i;

	memset(&client, 0, sizeof client);
	display = wl_display_connect(NULL);
	if (!display) {
		fprintf(stderr, "libwayland-shm-client: connect failed\n");
		return 1;
	}
	registry = wl_display_get_registry(display);
	wl_registry_add_listener(registry, &registry_listener, &client);
	wl_display_roundtrip(display);
	if (!client.compositor || !client.shm || !client.wm_base) {
		fprintf(stderr, "libwayland-shm-client: missing compositor, shm, or xdg_wm_base\n");
		return 1;
	}
	if (create_buffer(&client) < 0) {
		fprintf(stderr, "libwayland-shm-client: shm buffer failed\n");
		return 1;
	}
	client.surface = wl_compositor_create_surface(client.compositor);
	client.xdg_surface = xdg_wm_base_get_xdg_surface(client.wm_base, client.surface);
	xdg_surface_add_listener(client.xdg_surface, &xdg_surface_listener, &client);
	client.toplevel = xdg_surface_get_toplevel(client.xdg_surface);
	xdg_toplevel_add_listener(client.toplevel, &toplevel_listener, &client);
	xdg_toplevel_set_title(client.toplevel, "libwayland client");
	xdg_toplevel_set_app_id(client.toplevel, "wawona.libwayland");
	wl_surface_commit(client.surface);
	wl_display_roundtrip(display);

	for (i = 0; i < 200 && !client.closed; i++) {
		if (client.configured) {
			wl_surface_attach(client.surface, client.buffer, 0, 0);
			wl_surface_damage_buffer(client.surface, 0, 0, WIDTH, HEIGHT);
			wl_surface_commit(client.surface);
			client.frames++;
		}
		if (wl_display_roundtrip(display) < 0)
			break;
		Sleep(50);
	}

	printf("libwayland-shm-client: configured=%d frames=%d\n", client.configured, client.frames);
	wl_display_disconnect(display);
	return client.configured && client.frames > 0 ? 0 : 1;
}
