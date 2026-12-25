/* hearthmedia: opens any common video, gives its pictures as RGBA and its sound as 48 kHz stereo. See build.sh. */
#pragma once
#include <stdint.h>
#if defined(_WIN32)
#define HM __declspec(dllexport)
#else
#define HM __attribute__((visibility("default")))
#endif

typedef struct HmFile HmFile;
typedef struct HmPicture HmPicture;

/* Reads up to n bytes (0 at the end, below 0 when it fails); seeks to an absolute place (below 0 when it fails). */
typedef int (*HmRead)(void *io, uint8_t *to, int n);
typedef int64_t (*HmSeek)(void *io, int64_t to);

enum { HM_VIDEO = 1, HM_SOUND = 2 };

/* Opens the video track or the sound track of a file; NULL when it has none that can be decoded. */
HM HmFile *hm_open(void *io, HmRead read, HmSeek seek, int64_t size, int what, int threads);
HM void hm_close(HmFile *f);
/* Seconds; 0 when the file does not say. */
HM double hm_length(const HmFile *f);
/* The size the pictures are shown at, upright. */
HM void hm_size(const HmFile *f, int *w, int *h);
/* The next picture and its time in seconds; NULL at the end. The picture is freed by the caller. */
HM HmPicture *hm_next(HmFile *f, double *time);
/* 1 = leave out pictures no other picture needs, to catch up. */
HM void hm_hurry(HmFile *f, int on);
/* The next n stereo frames of 16-bit sound at 48 kHz; the clock starts at the start of the video. Returns the frames written, 0 at the end. */
HM int hm_sound(HmFile *f, int16_t *to, int n);
/* Goes to the key picture at or before this time (sound: to this very time). 0 when it worked. */
HM int hm_seek(HmFile *f, double time);
HM void hm_free_picture(HmPicture *p);
/* Draws a picture upright, as large as fits w x h but never above its own size. rgba holds w * h * 4 bytes; the size drawn comes back
 * in w and h, the rows are packed. 0 when it worked. */
HM int hm_draw(HmFile *f, const HmPicture *p, uint8_t *rgba, int *w, int *h);

/* ------------------------------------------------- making a video smaller (shrink.c, not on Android) */

typedef int (*HmWrite)(void *io, const uint8_t *from, int n); /* writes all of it; below 0 when it fails */
typedef int (*HmStep)(void *who, double done);                /* 0 to 1, now and then; anything but 0 stops the work */

typedef struct HmShrink {
    int side;        /* the shortest side at most, in pixels; never made larger */
    int bits;        /* for the pictures, per second */
    int sound_bits;
    int threads;
    double from, to; /* the part that is wanted, in seconds; to = 0: to the end */
} HmShrink;

/* Writes the video as an MP4 every client plays: H.264, upright, ordinary light, at most 60 pictures a second, with AAC sound. The sound may be
 * NULL. Both files are read from where the part starts. 0 when it worked, 1 when it was stopped, below 0 when it failed. */
HM int hm_shrink(HmFile *video, HmFile *sound, const HmShrink *how, void *out, HmWrite write, HmSeek seek, HmStep step, void *who);
