#pragma once
#include <stddef.h>
#include <stdint.h>
#ifdef __cplusplus
extern "C" {
#endif
typedef struct Wn Wn;
#include "../../WitchUI/native/draw.h"
typedef struct {
    float x, y, h;
    int32_t anchor, head, marked, marklen;
    size_t active, total, visible;
} Info;
Wn *wn_new(void);
void wn_free(Wn *);
int wn_frame(Wn *, void *, Painter, float, float, float, float, int, int);
Info wn_info(Wn *);
void wn_key(Wn *, int, int);
void wn_jump(Wn *, size_t);
float wn_origin(const Wn *);
void wn_scroll(Wn *, float);
void wn_input(Wn *, const uint8_t *, size_t, int, int, int, int);
void wn_release_text(Wn *);
const uint8_t *wn_text(Wn *, size_t *, int);
const uint8_t *wn_media_png(Wn *,size_t *);
int wn_attach(Wn *, const uint8_t *, size_t);
const uint8_t *wn_rich(Wn *, size_t *);
const uint8_t *wn_html(Wn *, size_t *);
const uint8_t *wn_rtf(Wn *, size_t *);
const uint8_t *wn_link(Wn *, size_t *);
int wn_paste(Wn *, const uint8_t *, size_t, int);
int wn_check(Wn *, int);
const uint8_t *wn_image(void);
enum {
    LEFT = 1,
    RIGHT,
    UP,
    DOWN,
    HOME_KEY,
    END_KEY,
    RETURN_KEY,
    BACKSPACE,
    DEL_KEY,
    UNDO_KEY,
    REDO_KEY,
    SELECTALL,
    BOLD,
    ITALIC,
    HIGHLIGHT,
    CANCEL_KEY,
    TAB_KEY,
    UNMARK
};
enum { PAINT = 0, CLICK = 1, DRAG = 2, RELEASE = 3, PREPARE = 4 };
#ifdef __cplusplus
}
#endif
