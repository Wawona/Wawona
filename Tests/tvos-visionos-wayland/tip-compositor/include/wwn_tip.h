#pragma once
#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef struct WwnTipHandle WwnTipHandle;

typedef struct WwnTipFrame {
  uint32_t width;
  uint32_t height;
  uint32_t stride;
  uint64_t generation;
  const uint8_t *pixels;
  size_t size;
} WwnTipFrame;

WwnTipHandle *wwn_tip_create(const char *socket_name, uint32_t output_w, uint32_t output_h);
int wwn_tip_dispatch(WwnTipHandle *handle);
void wwn_tip_set_output_size(WwnTipHandle *handle, uint32_t w, uint32_t h);
int wwn_tip_copy_frame(WwnTipHandle *handle, WwnTipFrame *out);
void wwn_tip_destroy(WwnTipHandle *handle);
int wwn_tip_inject_test_pattern(WwnTipHandle *handle, uint32_t width, uint32_t height);
/** Spawn in-process magenta-X wl_shm demo client (real client pixels). */
int wwn_tip_start_demo_client(WwnTipHandle *handle);
char *wwn_tip_socket_path(WwnTipHandle *handle);
void wwn_tip_string_free(char *s);

#ifdef __cplusplus
}
#endif
