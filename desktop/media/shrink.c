/* Makes a video smaller before it is sent. It reads through hearthmedia.c, so everything the apps can show can be sent smaller. */
#include "hearthmedia.h"
#include <libavcodec/avcodec.h>
#include <libavformat/avformat.h>
#include <libavutil/opt.h>
#include <libswscale/swscale.h>
#include <math.h>
#include <stdlib.h>

#ifdef __linux__
/* The C++ runtime inside asks for this name, which only a very new glibc (2.38) has. Same function; older systems keep working. */
__attribute__((visibility("hidden"))) unsigned long __isoc23_strtoul(const char *s, char **end, int base) { return strtoul(s, end, base); }
#endif

#define CLOCK 90000
#define RATE 48000

/* in hearthmedia.c */
void hm_full_sound(HmFile *f);

typedef struct Out {
    void *io;
    HmWrite write;
    HmSeek seek;
    int64_t at, size;
    AVIOContext *avio;
    AVFormatContext *fmt;
    AVCodecContext *video, *sound;
    AVStream *vs, *ss;
    AVPacket *pkt;
    AVFrame *rgb, *yuv, *wave;
    SwsContext *scale;
    uint8_t *px;
    int16_t *pcm;
    int64_t lasts;  /* the picture in the encoder, by CLOCK */
    int64_t played; /* sound frames given to the encoder */
} Out;

static int io_write(void *o, const uint8_t *from, int n) {
    Out *x = o;
    if (x->write(x->io, from, n) < 0)
        return AVERROR(EIO);
    x->at += n;
    x->size = FFMAX(x->size, x->at);
    return n;
}

static int64_t io_seek(void *o, int64_t to, int whence) {
    Out *x = o;
    whence &= ~AVSEEK_FORCE;
    if (whence == AVSEEK_SIZE)
        return x->size;
    if (whence == SEEK_CUR)
        to += x->at;
    else if (whence == SEEK_END)
        to += x->size;
    if (to < 0 || x->seek(x->io, to) < 0)
        return AVERROR(EIO);
    return x->at = to;
}

/* Gives a frame (NULL: the end) to an encoder and writes what comes out. */
static int put(Out *x, AVCodecContext *c, AVStream *s, AVFrame *f) {
    int e = avcodec_send_frame(c, f);
    if (e < 0)
        return e;
    for (;;) {
        e = avcodec_receive_packet(c, x->pkt);
        if (e == AVERROR(EAGAIN) || e == AVERROR_EOF)
            return 0;
        if (e < 0)
            return e;
        if (c == x->video) /* the encoder leaves it out, and the last picture would have no length */
            x->pkt->duration = x->lasts;
        av_packet_rescale_ts(x->pkt, c->time_base, s->time_base);
        x->pkt->stream_index = s->index;
        if ((e = av_interleaved_write_frame(x->fmt, x->pkt)) < 0)
            return e;
    }
}

static int add(Out *x, const AVCodec *codec, AVCodecContext *c, AVStream **s) {
    if (x->fmt->oformat->flags & AVFMT_GLOBALHEADER)
        c->flags |= AV_CODEC_FLAG_GLOBAL_HEADER;
    int e = avcodec_open2(c, codec, NULL);
    if (e < 0)
        return e;
    if (!(*s = avformat_new_stream(x->fmt, NULL)))
        return AVERROR(ENOMEM);
    (*s)->time_base = c->time_base;
    return avcodec_parameters_from_context((*s)->codecpar, c);
}

static int start(Out *x, const HmShrink *how, int w, int h, double fps, int with_sound) {
    int e;
    const int block = 64 << 10;
    uint8_t *buf = av_malloc(block);
    x->avio = buf ? avio_alloc_context(buf, block, 1, x, NULL, io_write, io_seek) : NULL;
    if (!x->avio) {
        av_free(buf);
        return AVERROR(ENOMEM);
    }
    if ((e = avformat_alloc_output_context2(&x->fmt, NULL, "mp4", NULL)) < 0)
        return e;
    x->fmt->pb = x->avio;
    x->fmt->flags |= AVFMT_FLAG_CUSTOM_IO;

    const AVCodec *codec = avcodec_find_encoder_by_name("libopenh264");
    AVCodecContext *c = x->video = codec ? avcodec_alloc_context3(codec) : NULL;
    if (!c)
        return AVERROR_ENCODER_NOT_FOUND;
    c->width = w;
    c->height = h;
    c->pix_fmt = AV_PIX_FMT_YUV420P;
    c->time_base = (AVRational){1, CLOCK};
    c->framerate = av_d2q(fps, 1001000);
    c->bit_rate = how->bits;
    c->rc_max_rate = how->bits * 2LL;
    c->gop_size = (int)lround(fps * 2);
    c->thread_count = av_clip(how->threads, 1, 4);
    c->profile = AV_PROFILE_H264_HIGH;
    c->colorspace = AVCOL_SPC_BT709;
    c->color_primaries = AVCOL_PRI_BT709;
    c->color_trc = AVCOL_TRC_BT709;
    c->color_range = AVCOL_RANGE_MPEG;
    av_opt_set(c->priv_data, "rc_mode", "bitrate", 0);
    if ((e = add(x, codec, c, &x->vs)) < 0)
        return e;

    if (with_sound) {
        codec = avcodec_find_encoder(AV_CODEC_ID_AAC);
        c = x->sound = codec ? avcodec_alloc_context3(codec) : NULL;
        if (!c)
            return AVERROR_ENCODER_NOT_FOUND;
        c->sample_fmt = AV_SAMPLE_FMT_FLTP;
        c->sample_rate = RATE;
        c->time_base = (AVRational){1, RATE};
        c->bit_rate = how->sound_bits;
        av_channel_layout_default(&c->ch_layout, 2);
        if ((e = add(x, codec, c, &x->ss)) < 0)
            return e;
        AVFrame *a = x->wave = av_frame_alloc();
        x->pcm = av_malloc_array(c->frame_size, 4);
        if (!a || !x->pcm)
            return AVERROR(ENOMEM);
        a->format = c->sample_fmt;
        a->sample_rate = RATE;
        a->nb_samples = c->frame_size;
        av_channel_layout_copy(&a->ch_layout, &c->ch_layout);
        if ((e = av_frame_get_buffer(a, 0)) < 0)
            return e;
    }

    x->pkt = av_packet_alloc();
    x->rgb = av_frame_alloc();
    x->yuv = av_frame_alloc();
    x->px = av_malloc_array(w * (size_t)h, 4);
    x->scale = sws_alloc_context();
    if (!x->pkt || !x->rgb || !x->yuv || !x->px || !x->scale)
        return AVERROR(ENOMEM);
    x->scale->flags = SWS_BILINEAR | SWS_ACCURATE_RND;
    x->scale->threads = 2;
    x->yuv->format = AV_PIX_FMT_YUV420P;
    x->yuv->width = w;
    x->yuv->height = h;
    x->yuv->colorspace = AVCOL_SPC_BT709;
    x->yuv->color_primaries = AVCOL_PRI_BT709;
    x->yuv->color_trc = AVCOL_TRC_BT709;
    x->yuv->color_range = AVCOL_RANGE_MPEG;
    if ((e = av_frame_get_buffer(x->yuv, 0)) < 0)
        return e;
    return avformat_write_header(x->fmt, NULL);
}

static int picture(Out *x, HmFile *f, const HmPicture *p, double time, double lasts) {
    int w = x->yuv->width, h = x->yuv->height, e;
    if ((e = hm_draw(f, p, x->px, &w, &h)) < 0)
        return e;
    AVFrame *r = x->rgb;
    r->format = AV_PIX_FMT_RGB0;
    r->width = w;
    r->height = h;
    r->data[0] = x->px;
    r->linesize[0] = w * 4;
    r->colorspace = AVCOL_SPC_RGB;
    r->color_range = AVCOL_RANGE_JPEG;
    r->color_primaries = AVCOL_PRI_BT709;
    r->color_trc = AVCOL_TRC_BT709;
    if ((e = av_frame_make_writable(x->yuv)) < 0 || (e = sws_scale_frame(x->scale, x->yuv, r)) < 0)
        return e;
    x->yuv->pts = llround(time * CLOCK);
    x->lasts = llround(lasts * CLOCK);
    return put(x, x->video, x->vs, x->yuv);
}

/* The sound up to about this time (seconds from the start of the part), in whole blocks but for the last. 1 when there is no more. */
static int sound_to(Out *x, HmFile *f, double time, int last) {
    AVFrame *a = x->wave;
    const int n = x->sound->frame_size;
    const int64_t end = llround(time * RATE);
    while (last ? x->played < end : x->played + n <= end) {
        int want = (int)FFMIN(n, end - x->played), got = hm_sound(f, x->pcm, want), e;
        if (got <= 0)
            return 1;
        if ((e = av_frame_make_writable(a)) < 0)
            return e;
        float *l = (float *)a->data[0], *r = (float *)a->data[1];
        for (int i = 0; i < n; i++) {
            l[i] = i < got ? x->pcm[i * 2] / 32768.f : 0;
            r[i] = i < got ? x->pcm[i * 2 + 1] / 32768.f : 0;
        }
        a->pts = x->played;
        x->played += got;
        if ((e = put(x, x->sound, x->ss, a)) < 0)
            return e;
        if (got < n)
            return 1;
    }
    return 0;
}

HM int hm_shrink(HmFile *video, HmFile *sound, const HmShrink *how, void *out, HmWrite write, HmSeek seek, HmStep step, void *who) {
    Out x = {.io = out, .write = write, .seek = seek};
    const double length = hm_length(video), to = how->to > 0 ? how->to : INFINITY, from = FFMAX(how->from, 0);
    const double all = FFMAX((isinf(to) ? length : FFMIN(to, FFMAX(length, 0.1))) - from, 0.1);
    HmPicture *p = NULL, *next = NULL;
    double at = 0, after = 0;
    int e = 0, silent = !sound, w, h;

    if (sound)
        hm_full_sound(sound);
    if (from > 0 && (hm_seek(video, from) < 0 || (sound && hm_seek(sound, from) < 0)))
        return -1;
    /* the picture that is on screen where the part starts, and the one after it, which tells the pace */
    p = hm_next(video, &at);
    if (!p)
        return -1;
    while ((next = hm_next(video, &after)) && after <= from + 0.0005) {
        hm_free_picture(p);
        p = next;
        at = after;
    }
    at = FFMAX(at, from);

    hm_size(video, &w, &h);
    double k = FFMIN(1, how->side / (double)FFMAX(1, FFMIN(w, h)));
    w = FFMAX(2, (int)lround(w * k / 2) * 2);
    h = FFMAX(2, (int)lround(h * k / 2) * 2);
    double fps = next && after > at ? av_clipd(1 / (after - at), 5, 60) : 30;
    if ((e = start(&x, how, w, h, fps, !silent)) < 0)
        goto end;

    /* a picture lasts until the next one, so the first one starts the part; what comes faster than 60 a second is left out (times in files
     * can be rounded to a thousandth) */
    double last = 0, due = 0;
    int count = 0;
    for (;;) {
        double t = at - from;
        if (at >= to)
            break;
        if (t >= due - 0.004) {
            if ((e = picture(&x, video, p, t, next ? FFMIN(after, to) - at : 1 / fps)) < 0)
                goto end;
            last = t;
            due = FFMAX(due + 1 / 60.0, t);
        }
        if (!silent) {
            if ((e = sound_to(&x, sound, t, 0)) < 0)
                goto end;
            silent = e;
        }
        if (step && count++ % 8 == 0 && step(who, av_clipd(t / all, 0, 1))) {
            e = 1;
            goto end;
        }
        hm_free_picture(p);
        p = next;
        at = after;
        if (!p)
            break;
        next = hm_next(video, &after);
    }
    /* the rest of the sound, to the end of the part or of the video */
    if (!silent && (e = sound_to(&x, sound, FFMAX(all, last + 1 / fps), 1)) < 0)
        goto end;
    if ((e = put(&x, x.video, x.vs, NULL)) < 0 || (x.sound && (e = put(&x, x.sound, x.ss, NULL)) < 0))
        goto end;
    e = av_write_trailer(x.fmt);
    if (e >= 0)
        e = x.avio->error < 0 ? x.avio->error : 0;
end:
    hm_free_picture(p);
    hm_free_picture(next);
    avcodec_free_context(&x.video);
    avcodec_free_context(&x.sound);
    avformat_free_context(x.fmt);
    if (x.avio) {
        av_freep(&x.avio->buffer);
        avio_context_free(&x.avio);
    }
    av_packet_free(&x.pkt);
    av_frame_free(&x.rgb);
    av_frame_free(&x.yuv);
    av_frame_free(&x.wave);
    sws_free_context(&x.scale);
    av_free(x.px);
    av_free(x.pcm);
    return e;
}
