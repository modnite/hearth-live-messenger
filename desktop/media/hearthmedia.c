#include "hearthmedia.h"
#include <libavcodec/avcodec.h>
#include <libavformat/avformat.h>
#include <libavutil/display.h>
#include <libavutil/imgutils.h>
#include <libavutil/opt.h>
#include <libswresample/swresample.h>
#include <libswscale/swscale.h>
#include <math.h>

#define RATE 48000

struct Light;

struct HmFile {
    void *io;
    HmRead read;
    HmSeek seek;
    int64_t size, at;
    AVIOContext *avio;
    AVFormatContext *fmt;
    AVCodecContext *dec;
    AVStream *st;
    AVPacket *pkt;
    AVFrame *frame;
    int turn; /* clockwise quarter turns */
    int draining;
    double last, step;
    HmPicture *held; /* decoded by a seek, the next one to give out */
    double held_time;
    /* pictures */
    SwsContext *scale;
    struct Light *light;
    AVFrame *small, *rgb;
    /* sound */
    SwrContext *swr;
    AVChannelLayout in_layout;
    int in_rate, in_fmt;
    int16_t *pcm;
    int pcm_cap, pcm_at, pcm_len;
    int64_t place; /* the next sound frame to give out */
    int64_t quiet; /* silent frames to give first */
    int full;      /* one channel goes to both sides at its own strength */
};

static int io_read(void *o, uint8_t *to, int n) {
    HmFile *f = o;
    int got = f->read(f->io, to, n);
    if (got == 0)
        return AVERROR_EOF;
    if (got < 0)
        return AVERROR(EIO);
    f->at += got;
    return got;
}

static int64_t io_seek(void *o, int64_t to, int whence) {
    HmFile *f = o;
    whence &= ~AVSEEK_FORCE;
    if (whence == AVSEEK_SIZE)
        return f->size;
    if (whence == SEEK_CUR)
        to += f->at;
    else if (whence == SEEK_END)
        to += f->size;
    if (to < 0 || f->seek(f->io, to) < 0)
        return AVERROR(EIO);
    return f->at = to;
}

HM void hm_close(HmFile *f) {
    if (!f)
        return;
    hm_free_picture(f->held);
    avcodec_free_context(&f->dec);
    if (f->fmt)
        avformat_close_input(&f->fmt);
    if (f->avio) {
        av_freep(&f->avio->buffer);
        avio_context_free(&f->avio);
    }
    av_packet_free(&f->pkt);
    av_frame_free(&f->frame);
    av_frame_free(&f->small);
    av_frame_free(&f->rgb);
    sws_free_context(&f->scale);
    av_freep(&f->light);
    swr_free(&f->swr);
    av_channel_layout_uninit(&f->in_layout);
    av_freep(&f->pcm);
    av_free(f);
}

HM HmFile *hm_open(void *io, HmRead read, HmSeek seek, int64_t size, int what, int threads) {
    av_log_set_level(AV_LOG_QUIET);
    HmFile *f = av_mallocz(sizeof *f);
    if (!f)
        return NULL;
    f->io = io;
    f->read = read;
    f->seek = seek;
    f->size = size;
    const int block = 32 << 10;
    uint8_t *buf = av_malloc(block);
    f->avio = buf ? avio_alloc_context(buf, block, 0, f, io_read, NULL, io_seek) : NULL;
    f->fmt = avformat_alloc_context();
    f->pkt = av_packet_alloc();
    f->frame = av_frame_alloc();
    if (!f->avio || !f->fmt || !f->pkt || !f->frame)
        goto no;
    f->fmt->pb = f->avio;
    f->fmt->flags |= AVFMT_FLAG_CUSTOM_IO;
    /* never follow a reference in the file to another file */
    f->fmt->protocol_whitelist = av_strdup("none");
    if (avformat_open_input(&f->fmt, NULL, NULL, NULL) < 0 || avformat_find_stream_info(f->fmt, NULL) < 0)
        goto no;
    const AVCodec *codec = NULL;
    int n = av_find_best_stream(f->fmt, what == HM_SOUND ? AVMEDIA_TYPE_AUDIO : AVMEDIA_TYPE_VIDEO, -1, -1, &codec, 0);
    if (n < 0 || !codec)
        goto no;
    f->st = f->fmt->streams[n];
    if (f->st->disposition & AV_DISPOSITION_ATTACHED_PIC)
        goto no;
    for (unsigned i = 0; i < f->fmt->nb_streams; i++)
        f->fmt->streams[i]->discard = (int)i == n ? AVDISCARD_DEFAULT : AVDISCARD_ALL;
    f->dec = avcodec_alloc_context3(codec);
    if (!f->dec || avcodec_parameters_to_context(f->dec, f->st->codecpar) < 0)
        goto no;
    f->dec->pkt_timebase = f->st->time_base;
    f->dec->thread_count = threads;
    f->dec->max_pixels = 8192 * 8192;
    if (avcodec_open2(f->dec, codec, NULL) < 0)
        goto no;
    if (what != HM_SOUND) {
        AVRational r = av_guess_frame_rate(f->fmt, f->st, NULL);
        f->step = r.num > 0 && r.den > 0 ? (double)r.den / r.num : 1 / 30.0;
        const AVPacketSideData *m = av_packet_side_data_get(f->st->codecpar->coded_side_data, f->st->codecpar->nb_coded_side_data, AV_PKT_DATA_DISPLAYMATRIX);
        if (m && m->size >= 9 * sizeof(int32_t)) {
            double a = av_display_rotation_get((const int32_t *)m->data); /* anticlockwise */
            if (!isnan(a))
                f->turn = ((int)lround(-a / 90) % 4 + 4) % 4;
        }
    }
    f->last = -1;
    return f;
no:
    hm_close(f);
    return NULL;
}

static double start_of(const HmFile *f) { return f->fmt->start_time == AV_NOPTS_VALUE ? 0 : f->fmt->start_time / (double)AV_TIME_BASE; }

HM double hm_length(const HmFile *f) {
    if (f->fmt->duration > 0)
        return f->fmt->duration / (double)AV_TIME_BASE;
    return f->st->duration > 0 ? f->st->duration * av_q2d(f->st->time_base) : 0;
}

/* The size as shown, before turning: pixels that are not square are evened out. */
static void shown(const HmFile *f, int w, int h, AVRational sar, int *ow, int *oh) {
    if (sar.num <= 0 || sar.den <= 0)
        sar = f->st->sample_aspect_ratio;
    double k = sar.num > 0 && sar.den > 0 ? av_q2d(sar) : 1;
    if (k < 0.1 || k > 10)
        k = 1;
    *ow = k > 1 ? w : FFMAX(1, (int)lround(w * k));
    *oh = k > 1 ? FFMAX(1, (int)lround(h / k)) : h;
}

HM void hm_size(const HmFile *f, int *w, int *h) {
    int a, b;
    shown(f, f->dec->width, f->dec->height, f->dec->sample_aspect_ratio, &a, &b);
    *w = f->turn & 1 ? b : a;
    *h = f->turn & 1 ? a : b;
}

/* The next decoded frame of the track in f->frame. */
static int decode(HmFile *f) {
    for (;;) {
        int e = avcodec_receive_frame(f->dec, f->frame);
        if (e >= 0)
            return 1;
        if (e == AVERROR_EOF || f->draining)
            return 0;
        /* anything else: a broken part is stepped over */
        for (;;) {
            e = av_read_frame(f->fmt, f->pkt);
            if (e < 0) {
                f->draining = 1;
                avcodec_send_packet(f->dec, NULL);
                break;
            }
            int ours = f->pkt->stream_index == f->st->index;
            if (ours)
                avcodec_send_packet(f->dec, f->pkt);
            av_packet_unref(f->pkt);
            if (ours)
                break;
        }
    }
}

HM HmPicture *hm_next(HmFile *f, double *time) {
    if (f->held) {
        HmPicture *p = f->held;
        *time = f->held_time;
        f->held = NULL;
        return p;
    }
    if (!decode(f))
        return NULL;
    AVFrame *p = av_frame_alloc();
    if (!p)
        return NULL;
    av_frame_move_ref(p, f->frame);
    int64_t ts = p->best_effort_timestamp;
    double t = ts == AV_NOPTS_VALUE ? (f->last < 0 ? 0 : f->last + f->step) : ts * av_q2d(f->st->time_base) - start_of(f);
    *time = f->last = FFMAX(t, 0);
    return (HmPicture *)p;
}

HM void hm_hurry(HmFile *f, int on) { f->dec->skip_frame = on ? AVDISCARD_NONREF : AVDISCARD_DEFAULT; }

HM void hm_free_picture(HmPicture *p) {
    AVFrame *a = (AVFrame *)p;
    av_frame_free(&a);
}

static int go(HmFile *f, double time) {
    int64_t at = llround((FFMAX(time, 0) + start_of(f)) / av_q2d(f->st->time_base));
    /* the start of a file that is cut into packets by time (.ts, .mpg) is its first byte */
    int e = time <= 0 && (f->fmt->iformat->flags & AVFMT_TS_DISCONT) ? av_seek_frame(f->fmt, -1, 0, AVSEEK_FLAG_BYTE) : -1;
    if (e < 0)
        e = av_seek_frame(f->fmt, f->st->index, at, AVSEEK_FLAG_BACKWARD);
    if (e < 0)
        e = avformat_seek_file(f->fmt, f->st->index, INT64_MIN, at, INT64_MAX, 0);
    if (e < 0)
        return e;
    avcodec_flush_buffers(f->dec);
    f->draining = 0;
    f->last = -1;
    if (f->swr)
        swr_free(&f->swr);
    f->pcm_at = f->pcm_len = 0;
    f->quiet = 0;
    f->place = llround(FFMAX(time, 0) * RATE);
    return 0;
}

HM int hm_seek(HmFile *f, double time) {
    hm_free_picture(f->held);
    f->held = NULL;
    if (f->dec->codec_type != AVMEDIA_TYPE_VIDEO)
        return go(f, time);
    /* files without an index (.ts, .mpg) can end up between two key pictures, with nothing to show until the next: then from further back */
    for (double back = 0;; back = back > 0 ? back * 4 : 2) {
        double from = FFMAX(time - back, 0);
        int e = go(f, from);
        if (e < 0)
            return e;
        f->held = hm_next(f, &f->held_time);
        if (from <= 0 || (f->held && f->held_time <= time + f->step))
            return 0;
        hm_free_picture(f->held);
        f->held = NULL;
    }
}

/* Fills f->pcm with the next decoded sound, lined up with the clock. */
static int more_sound(HmFile *f) {
    while (decode(f)) {
        AVFrame *a = f->frame;
        if (!f->swr || a->sample_rate != f->in_rate || a->format != f->in_fmt || av_channel_layout_compare(&a->ch_layout, &f->in_layout)) {
            AVChannelLayout two = AV_CHANNEL_LAYOUT_STEREO;
            swr_free(&f->swr);
            if (swr_alloc_set_opts2(&f->swr, &two, AV_SAMPLE_FMT_S16, RATE, &a->ch_layout, a->format, a->sample_rate, 0, NULL) < 0
                || (f->full && a->ch_layout.nb_channels == 1 && swr_set_matrix(f->swr, (const double[]){1, 1}, 1) < 0) || swr_init(f->swr) < 0) {
                swr_free(&f->swr);
                continue;
            }
            f->in_rate = a->sample_rate;
            f->in_fmt = a->format;
            av_channel_layout_copy(&f->in_layout, &a->ch_layout);
        }
        int room = swr_get_out_samples(f->swr, a->nb_samples);
        if (room <= 0)
            continue;
        if (room > f->pcm_cap) {
            av_freep(&f->pcm);
            f->pcm_cap = 0;
            if (!(f->pcm = av_malloc_array(room, 4)))
                return 0;
            f->pcm_cap = room;
        }
        int64_t late = swr_get_delay(f->swr, RATE);
        uint8_t *out = (uint8_t *)f->pcm;
        int n = swr_convert(f->swr, &out, room, (const uint8_t **)a->extended_data, a->nb_samples);
        if (n <= 0)
            continue;
        f->pcm_at = 0;
        f->pcm_len = n;
        if (a->best_effort_timestamp != AV_NOPTS_VALUE) {
            int64_t from = llround((a->best_effort_timestamp * av_q2d(f->st->time_base) - start_of(f)) * RATE) - late;
            int64_t gap = from - f->place;
            if (gap > RATE / 50) { /* a hole, or sound that starts later than the picture */
                f->quiet = gap;
            } else if (gap < -RATE / 50) { /* before the place asked for */
                if (-gap >= n)
                    continue;
                f->pcm_at = (int)-gap;
            }
        }
        return 1;
    }
    return 0;
}

void hm_full_sound(HmFile *f) { f->full = 1; }

HM int hm_sound(HmFile *f, int16_t *to, int n) {
    int done = 0;
    while (done < n) {
        if (f->quiet > 0) {
            int k = (int)FFMIN(f->quiet, n - done);
            memset(to + done * 2, 0, k * 4);
            f->quiet -= k;
            f->place += k;
            done += k;
        } else if (f->pcm_at < f->pcm_len) {
            int k = FFMIN(f->pcm_len - f->pcm_at, n - done);
            memcpy(to + done * 2, f->pcm + f->pcm_at * 2, k * 4);
            f->pcm_at += k;
            f->place += k;
            done += k;
        } else if (!more_sound(f)) {
            break;
        }
    }
    return done;
}

/* ---------------------------------------------------------------- drawing */

static int fit(AVFrame **p, int w, int h, enum AVPixelFormat fmt) {
    if (*p && (*p)->width == w && (*p)->height == h && (*p)->format == fmt)
        return 0;
    av_frame_free(p);
    if (!(*p = av_frame_alloc()))
        return -1;
    (*p)->width = w;
    (*p)->height = h;
    (*p)->format = fmt;
    return av_frame_get_buffer(*p, 0);
}

static int bright(const AVFrame *s) { return s->color_trc == AVCOL_TRC_ARIB_STD_B67 || s->color_trc == AVCOL_TRC_SMPTE2084; }

/* HDR on an ordinary screen: ordinary white (203 nits) and everything below keep nearly their own brightness, what is brighter is eased in
 * under the top. HLG is what iPhones film in, PQ (HDR10) what most others do. */
#define FINE 4096
struct Light {
    int trc;
    float linear[FINE];         /* the signal as light */
    float eye[FINE];            /* HLG: the screen's part, by brightness */
    float ease[FINE], ease_top; /* what to multiply by, by the square root of the brightest colour */
    uint8_t out[FINE + 1];      /* light as an 8-bit colour, by its square root */
};

static struct Light *light_for(HmFile *f, int trc) {
    struct Light *l = f->light;
    if (l && l->trc == trc)
        return l;
    if (!l && !(l = f->light = av_malloc(sizeof *l)))
        return NULL;
    const double top = 1000 / 203.0, knee = 0.5;
    l->trc = trc;
    l->ease_top = top;
    for (int i = 0; i < FINE; i++) {
        double v = i / (FINE - 1.0);
        if (trc == AVCOL_TRC_ARIB_STD_B67) {
            l->linear[i] = v <= 0.5 ? v * v / 3 : (exp((v - 0.55991073) / 0.17883277) + 0.28466892) / 12;
            l->eye[i] = top * pow(v, 0.2);
        } else {
            double p = pow(v, 1 / 78.84375);
            l->linear[i] = pow(FFMAX(p - 0.8359375, 0) / (18.8515625 - 18.6875 * p), 1 / 0.1593017578125) * 10000 / 203;
        }
        double x = v * v * top, y = x;
        if (x > knee) {
            double t = (x - knee) / (1 - knee), m = (top - knee) / (1 - knee);
            y = knee + (1 - knee) * t * (1 + t / (m * m)) / (1 + t);
        }
        l->ease[i] = x > 0 ? y / x : 1;
    }
    for (int i = 0; i <= FINE; i++)
        l->out[i] = lround(255 * pow(i / (double)FINE, 2 / 2.2));
    return l;
}

static void ease(const struct Light *l, const AVFrame *from, AVFrame *to) {
    const int hlg = l->trc == AVCOL_TRC_ARIB_STD_B67, wide = from->color_primaries == AVCOL_PRI_BT2020 || from->color_primaries == AVCOL_PRI_UNSPECIFIED;
    const float back = 1 / l->ease_top;
    for (int y = 0; y < from->height; y++) {
        const uint16_t *s = (const uint16_t *)(from->data[0] + (ptrdiff_t)y * from->linesize[0]);
        uint8_t *d = to->data[0] + (ptrdiff_t)y * to->linesize[0];
        for (int x = 0; x < from->width; x++, s += 3, d += 4) {
            float r = l->linear[s[0] >> 4], g = l->linear[s[1] >> 4], b = l->linear[s[2] >> 4];
            if (hlg) {
                float k = l->eye[(int)((0.2627f * r + 0.6780f * g + 0.0593f * b) * (FINE - 1))];
                r *= k, g *= k, b *= k;
            }
            if (wide) { /* BT.2020 colours to BT.709 */
                float R = 1.6605f * r - 0.5876f * g - 0.0728f * b, G = -0.1246f * r + 1.1329f * g - 0.0083f * b;
                b = -0.0182f * r - 0.1006f * g + 1.1187f * b;
                r = R, g = G;
            }
            float m = FFMAX(FFMAX(r, g), b);
            float k = l->ease[(int)(sqrtf(av_clipf(m * back, 0, 1)) * (FINE - 1))];
            d[0] = l->out[(int)(sqrtf(av_clipf(r * k, 0, 1)) * FINE)];
            d[1] = l->out[(int)(sqrtf(av_clipf(g * k, 0, 1)) * FINE)];
            d[2] = l->out[(int)(sqrtf(av_clipf(b * k, 0, 1)) * FINE)];
            d[3] = 255;
        }
    }
}

HM int hm_draw(HmFile *f, const HmPicture *pic, uint8_t *rgba, int *w, int *h) {
    const AVFrame *s = (const AVFrame *)pic;
    int sw, sh;
    shown(f, s->width, s->height, s->sample_aspect_ratio, &sw, &sh);
    int side = f->turn & 1;
    int bw = side ? *h : *w, bh = side ? *w : *h; /* the space, turned like the stored picture */
    double k = FFMIN(FFMIN(bw / (double)sw, bh / (double)sh), 1);
    int dw = av_clip((int)lround(sw * k), 1, bw), dh = av_clip((int)lround(sh * k), 1, bh);
    int hdr = bright(s);

    /* to the size it is shown at; HDR keeps its own light until the next step */
    if (fit(hdr ? &f->small : &f->rgb, dw, dh, hdr ? AV_PIX_FMT_RGB48 : AV_PIX_FMT_RGBA) < 0)
        return -1;
    AVFrame *d = hdr ? f->small : f->rgb;
    if (!f->scale) {
        if (!(f->scale = sws_alloc_context()))
            return -1;
        f->scale->flags = SWS_BILINEAR;
        f->scale->threads = 2;
    }
    AVFrame *in = av_frame_clone(s);
    if (!in)
        return -1;
    if (in->colorspace == AVCOL_SPC_UNSPECIFIED)
        in->colorspace = s->height >= 720 || s->width >= 1280 ? AVCOL_SPC_BT709 : AVCOL_SPC_SMPTE170M;
    /* only the size and the YUV matrix change here, so both ends carry the same light */
    if (!hdr) {
        in->color_trc = AVCOL_TRC_BT709;
        if (in->color_primaries != AVCOL_PRI_BT2020 && in->color_primaries != AVCOL_PRI_SMPTE432)
            in->color_primaries = AVCOL_PRI_BT709;
    }
    d->colorspace = AVCOL_SPC_RGB;
    d->color_range = AVCOL_RANGE_JPEG;
    d->color_trc = in->color_trc;
    d->color_primaries = in->color_primaries;
    int e = sws_scale_frame(f->scale, d, in);
    av_frame_free(&in);
    if (e < 0)
        return e;
    if (hdr) {
        struct Light *l = light_for(f, s->color_trc);
        if (!l || fit(&f->rgb, dw, dh, AV_PIX_FMT_RGBA) < 0)
            return -1;
        ease(l, f->small, f->rgb);
    }

    *w = side ? dh : dw;
    *h = side ? dw : dh;
    uint32_t *o = (uint32_t *)rgba;
    const uint8_t *from = f->rgb->data[0];
    const int line = f->rgb->linesize[0];
    if (f->turn == 0) {
        for (int y = 0; y < dh; y++)
            memcpy(o + (size_t)y * dw, from + (ptrdiff_t)y * line, dw * 4);
        return 0;
    }
    for (int y = 0; y < dh; y++) {
        const uint32_t *r = (const uint32_t *)(from + (ptrdiff_t)y * line);
        for (int x = 0; x < dw; x++) {
            size_t at = f->turn == 1 ? (size_t)x * dh + (dh - 1 - y) : f->turn == 2 ? (size_t)(dh - 1 - y) * dw + (dw - 1 - x) : (size_t)(dw - 1 - x) * dh + y;
            o[at] = r[x];
        }
    }
    return 0;
}
