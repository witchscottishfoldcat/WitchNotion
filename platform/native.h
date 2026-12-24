#pragma once
#include <stddef.h>
#include <stdint.h>
#ifdef __cplusplus
extern "C" {
#endif
typedef struct Wn Wn;
void wn_key(Wn *, int, int);
void wn_release_text(Wn *);
const uint8_t *wn_text(Wn *, size_t *, int);
const uint8_t *wn_media_png(Wn *,size_t *);
int wn_attach(Wn *, const uint8_t *, size_t);
const uint8_t *wn_rich(Wn *, size_t *);
const uint8_t *wn_html(Wn *, size_t *);
const uint8_t *wn_rtf(Wn *, size_t *);
int wn_paste(Wn *, const uint8_t *, size_t, int);
enum { BACKSPACE = 8 };
#ifdef __cplusplus
}
#endif
