/* hearthmedia for Android: the functions of org.hearth.messenger.media.Native. */
#include "hearthmedia.h"
#include <jni.h>
#include <stdlib.h>

typedef struct {
    HmFile *file;
    HmPicture *next; /* decoded, not drawn yet */
    HmPicture *last; /* the one on screen, for drawing it again */
    JavaVM *vm;
    jobject io;
    jmethodID read, seek;
    jbyteArray part;
} Open;

#define PART (32 << 10)

static JNIEnv *env_of(Open *o) {
    JNIEnv *e = NULL;
    (*o->vm)->GetEnv(o->vm, (void **)&e, JNI_VERSION_1_6);
    return e;
}

/* Only called while one of the functions below runs, so always on a thread Java knows. */
static int on_read(void *p, uint8_t *to, int n) {
    Open *o = p;
    JNIEnv *e = env_of(o);
    if (!e || (*e)->ExceptionCheck(e))
        return -1;
    jint got = (*e)->CallIntMethod(e, o->io, o->read, o->part, n < PART ? n : PART);
    if ((*e)->ExceptionCheck(e)) {
        (*e)->ExceptionClear(e);
        return -1;
    }
    if (got > PART || got > n)
        return -1;
    if (got > 0)
        (*e)->GetByteArrayRegion(e, o->part, 0, got, (jbyte *)to);
    return got;
}

static int64_t on_seek(void *p, int64_t to) {
    Open *o = p;
    JNIEnv *e = env_of(o);
    if (!e || (*e)->ExceptionCheck(e))
        return -1;
    jlong at = (*e)->CallLongMethod(e, o->io, o->seek, (jlong)to);
    if ((*e)->ExceptionCheck(e)) {
        (*e)->ExceptionClear(e);
        return -1;
    }
    return at;
}

#define FN(type, name) JNIEXPORT type JNICALL Java_org_hearth_messenger_media_Native_##name
#define OPEN ((Open *)(intptr_t)at)

static void shut(JNIEnv *e, Open *o) {
    hm_free_picture(o->next);
    hm_free_picture(o->last);
    hm_close(o->file);
    if (o->io)
        (*e)->DeleteGlobalRef(e, o->io);
    if (o->part)
        (*e)->DeleteGlobalRef(e, o->part);
    free(o);
}

FN(jlong, open)(JNIEnv *e, jobject self, jobject io, jlong size, jboolean sound, jint threads) {
    Open *o = calloc(1, sizeof *o);
    if (!o)
        return 0;
    (*e)->GetJavaVM(e, &o->vm);
    jclass c = (*e)->GetObjectClass(e, io);
    o->read = (*e)->GetMethodID(e, c, "read", "([BI)I");
    o->seek = o->read ? (*e)->GetMethodID(e, c, "seek", "(J)J") : NULL;
    jbyteArray part = o->seek ? (*e)->NewByteArray(e, PART) : NULL;
    if (part) {
        o->io = (*e)->NewGlobalRef(e, io);
        o->part = (*e)->NewGlobalRef(e, part);
        (*e)->DeleteLocalRef(e, part);
    }
    if (o->io && o->part)
        o->file = hm_open(o, on_read, on_seek, size, sound ? HM_SOUND : HM_VIDEO, threads);
    if (!o->file) {
        shut(e, o);
        return 0;
    }
    return (jlong)(intptr_t)o;
}

FN(void, close)(JNIEnv *e, jobject self, jlong at) { shut(e, OPEN); }

FN(jdouble, length)(JNIEnv *e, jobject self, jlong at) { return hm_length(OPEN->file); }

/* width << 32 | height, as shown */
FN(jlong, size)(JNIEnv *e, jobject self, jlong at) {
    int w, h;
    hm_size(OPEN->file, &w, &h);
    return (jlong)w << 32 | h;
}

/* Decodes the next picture and gives its time; below 0 at the end. */
FN(jdouble, next)(JNIEnv *e, jobject self, jlong at) {
    double t = -1;
    HmPicture *p = hm_next(OPEN->file, &t);
    if (!p)
        return -1;
    hm_free_picture(OPEN->next);
    OPEN->next = p;
    return t;
}

/* Draws the newest decoded picture into a direct buffer of w * h * 4 bytes; gives back the size drawn, 0 when it failed. */
FN(jlong, draw)(JNIEnv *e, jobject self, jlong at, jobject buffer, jint w, jint h) {
    if (OPEN->next) {
        hm_free_picture(OPEN->last);
        OPEN->last = OPEN->next;
        OPEN->next = NULL;
    }
    uint8_t *px = (*e)->GetDirectBufferAddress(e, buffer);
    if (!px || !OPEN->last || w <= 0 || h <= 0 || (*e)->GetDirectBufferCapacity(e, buffer) < (jlong)w * h * 4)
        return 0;
    return hm_draw(OPEN->file, OPEN->last, px, &w, &h) == 0 ? (jlong)w << 32 | h : 0;
}

FN(void, hurry)(JNIEnv *e, jobject self, jlong at, jboolean on) { hm_hurry(OPEN->file, on); }

FN(jboolean, seek)(JNIEnv *e, jobject self, jlong at, jdouble to) { return hm_seek(OPEN->file, to) == 0; }

/* 48 kHz stereo; the frames written, 0 at the end. */
FN(jint, sound)(JNIEnv *e, jobject self, jlong at, jshortArray to) {
    int16_t b[2048];
    jint n = (*e)->GetArrayLength(e, to) / 2, done = 0;
    while (done < n) {
        int k = hm_sound(OPEN->file, b, n - done < 1024 ? n - done : 1024);
        if (k <= 0)
            break;
        (*e)->SetShortArrayRegion(e, to, done * 2, k * 2, b);
        done += k;
    }
    return done;
}
