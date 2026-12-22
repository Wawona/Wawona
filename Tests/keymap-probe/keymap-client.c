/* Minimal wl_seat / wl_keyboard client. No GTK, no libxkbcommon. */
#include <errno.h>
#include <fcntl.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include <sys/un.h>
#include <unistd.h>

static int fd;
static uint32_t next_id = 1;
static char stash[65536];
static size_t stash_len;
static int stash_fds[8];
static int stash_nfds;

static void die(const char *m) { perror(m); exit(1); }

static void send_raw(const void *p, size_t n) {
    const char *b = p;
    while (n) {
        ssize_t w = write(fd, b, n);
        if (w < 0) die("write");
        b += w; n -= (size_t)w;
    }
}

static void put_u32(uint32_t *buf, int *n, uint32_t v) { buf[(*n)++] = v; }

static void request(uint32_t obj, uint16_t op, uint32_t *body, int nwords) {
    uint32_t hdr[2];
    uint32_t size = (uint32_t)(8 + nwords * 4);
    hdr[0] = obj;
    hdr[1] = (size << 16) | op;
    send_raw(hdr, 8);
    if (nwords) send_raw(body, (size_t)nwords * 4);
}

struct msg {
    uint32_t obj, op, size;
    uint32_t body[256];
    int nfds;
    int fds[8];
};

static int fill_stash(void) {
    char cbuf[CMSG_SPACE(sizeof(int) * 8)];
    struct iovec iov = { .iov_base = stash + stash_len, .iov_len = sizeof stash - stash_len };
    struct msghdr mh;
    memset(&mh, 0, sizeof mh);
    mh.msg_iov = &iov;
    mh.msg_iovlen = 1;
    mh.msg_control = cbuf;
    mh.msg_controllen = sizeof cbuf;
    ssize_t n = recvmsg(fd, &mh, 0);
    if (n <= 0) return -1;
    {
        for (struct cmsghdr *c = CMSG_FIRSTHDR(&mh); c; c = CMSG_NXTHDR(&mh, c)) {
            if (c->cmsg_level == SOL_SOCKET && c->cmsg_type == SCM_RIGHTS) {
                int count = (int)((c->cmsg_len - CMSG_LEN(0)) / sizeof(int));
                int *fds = (int *)CMSG_DATA(c);
                for (int i = 0; i < count && stash_nfds < 8; i++) stash_fds[stash_nfds++] = fds[i];
            }
        }
    }
    stash_len += (size_t)n;
    return 0;
}

static int recv_msg(struct msg *m) {
    while (stash_len < 8) {
        if (fill_stash() < 0) return -1;
    }
    uint32_t *hdr = (uint32_t *)stash;
    m->size = hdr[1] >> 16;
    if (m->size < 8 || m->size > 8 + sizeof m->body) return -1;
    while (stash_len < m->size) {
        if (fill_stash() < 0) return -1;
    }
    m->obj = hdr[0];
    m->op = hdr[1] & 0xffff;
    memcpy(m->body, stash + 8, m->size - 8);
    m->nfds = stash_nfds;
    memcpy(m->fds, stash_fds, sizeof m->fds);
    memmove(stash, stash + m->size, stash_len - m->size);
    stash_len -= m->size;
    return 0;
}

static uint32_t new_id(void) { return ++next_id; }

int main(int argc, char **argv) {
    const char *dir = argc > 1 ? argv[1] : "/tmp/wawona-aa04b-rt";
    const char *name = argc > 2 ? argv[2] : "wayland-0";
    char path[512];
    snprintf(path, sizeof path, "%s/%s", dir, name);
    fd = socket(AF_UNIX, SOCK_STREAM, 0);
    if (fd < 0) die("socket");
    struct sockaddr_un addr = { .sun_family = AF_UNIX };
    snprintf(addr.sun_path, sizeof addr.sun_path, "%s", path);
    if (connect(fd, (struct sockaddr *)&addr, sizeof addr) < 0) die("connect");
    next_id = 1;
    uint32_t registry = new_id();
    uint32_t body[8];
    int n = 0;
    put_u32(body, &n, registry);
    request(1, 1, body, n); /* get_registry */
    uint32_t cb = new_id();
    n = 0; put_u32(body, &n, cb);
    request(1, 0, body, n); /* sync */
    uint32_t seat_name = 0;
    int seat_ver = 0;
    for (;;) {
        struct msg m;
        if (recv_msg(&m) < 0) die("recv");
        if (m.obj == registry && m.op == 0) {
            uint32_t name_id = m.body[0];
            uint32_t len = m.body[1];
            char iface[128] = {0};
            uint32_t chars = len;
            if (chars > sizeof iface - 1) chars = sizeof iface - 1;
            memcpy(iface, &m.body[2], chars);
            uint32_t pad = (len + 3) & ~3u;
            uint32_t ver = m.body[2 + pad / 4];
            if (strcmp(iface, "wl_seat") == 0) { seat_name = name_id; seat_ver = ver > 7 ? 7 : (int)ver; }
        }
        if (m.obj == cb && m.op == 0) break;
    }
    if (!seat_name) { fprintf(stderr, "no wl_seat\n"); return 2; }
    uint32_t seat = new_id();
    char iface[] = "wl_seat";
    uint32_t ilen = sizeof iface;
    n = 0;
    put_u32(body, &n, seat_name);
    put_u32(body, &n, ilen);
    memcpy(&body[n], iface, ilen);
    n += (int)((ilen + 3) / 4);
    put_u32(body, &n, (uint32_t)seat_ver);
    put_u32(body, &n, seat);
    request(registry, 0, body, n);
    uint32_t kbd = new_id();
    n = 0; put_u32(body, &n, kbd);
    request(seat, 1, body, n); /* get_keyboard */
    cb = new_id();
    n = 0; put_u32(body, &n, cb);
    request(1, 0, body, n);
    for (;;) {
        struct msg m;
        if (recv_msg(&m) < 0) die("recv2");
        if (m.obj == kbd && m.op == 0) {
            uint32_t format = m.body[0];
            uint32_t size = m.body[1];
            if (m.nfds < 1) { fprintf(stderr, "keymap without fd\n"); return 3; }
            char *buf = calloc(1, size + 1);
            uint32_t got = 0;
            while (got < size) {
                ssize_t r = pread(m.fds[0], buf + got, size - got, got);
                if (r <= 0) break;
                got += (uint32_t)r;
            }
            FILE *out = fopen("/tmp/wawona-aa04b-keymap.txt", "w");
            if (!out) die("fopen");
            fwrite(buf, 1, got, out);
            fclose(out);
            printf("format=%u size=%u read=%u\n", format, size, got);
            return 0;
        }
        if (m.obj == 1 && m.op == 0) {
            fprintf(stderr, "protocol error object %u\n", m.body[0]);
            return 4;
        }
    }
}
