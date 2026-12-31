#define _POSIX_C_SOURCE 200809L
#include <math.h>
#include <float.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <time.h>
#include <pthread.h>

typedef struct {
    unsigned n;
    size_t len;
    double *coupon, *yield, *price, *out[2];
} Block;

#define LANES 8
static inline void prices(unsigned n, size_t len, const double *restrict c,
                          const double *restrict y, double *restrict out) {
    int valid = 1;
    for (size_t i = 0; i < len; i++)
        valid &= (y[i] > -2.) & (y[i] <= DBL_MAX);
    if (!valid) exit(2);
    const int top = 30 - __builtin_clz(n);
    size_t i = 0;
    for (; i + LANES <= len; i += LANES) {
        double q[LANES], df[LANES], ann[LANES];
        for (int j = 0; j < LANES; j++)
            df[j] = ann[j] = q[j] = 1. / (1. + .5 * y[i+j]);
        for (int b = top; b >= 0; b--) {
            for (int j = 0; j < LANES; j++) {
                ann[j] *= 1. + df[j];
                df[j] *= df[j];
            }
            if (n & (1u << b)) {
                for (int j = 0; j < LANES; j++) {
                    df[j] *= q[j];
                    ann[j] += df[j];
                }
            }
        }
        for (int j = 0; j < LANES; j++)
            out[i+j] = 100. * df[j] + 50. * c[i+j] * ann[j];
    }
    for (; i < len; i++) {
        double q = 1. / (1. + .5 * y[i]), df = q, ann = q;
        for (int b = top; b >= 0; b--) {
            ann *= 1. + df;
            df *= df;
            if (n & (1u << b)) {
                df *= q;
                ann += df;
            }
        }
        out[i] = 100. * df + 50. * c[i] * ann;
    }
    for (size_t i = 0; i < len; i++)
        valid &= isfinite(out[i]);
    if (!valid) exit(2);
}

static inline double solve(unsigned n, double c, double price) {
    if (!isfinite(c) || c < 0. || !isfinite(price) || price <= 0.) exit(2);
    double lo = -2., hi = INFINITY, y = c;
    for (int iter = 0; iter < 128; iter++) {
        double q = 1. / (1. + .5 * y), df = q, ann = q, moment = q;
        unsigned k = 1;
        for (int b = 30 - __builtin_clz(n); b >= 0; b--) {
            moment += df * (moment + k * ann);
            ann *= 1. + df;
            df *= df;
            k *= 2;
            if (n & (1u << b)) {
                k++;
                df *= q;
                ann += df;
                moment += k * df;
            }
        }
        double diff = 100. * df + 50. * c * ann - price;
        if (fabs(diff) <= 2e-14 * price) return y;
        if (diff > 0. || !isfinite(diff)) lo = y;
        else hi = y;
        double slope = 100. * n * df + 50. * c * moment;
        double next = y + (2. + y) * diff / slope;
        y = next > lo && next < hi ? next :
            (isfinite(hi) ? lo * .5 + hi * .5 : 2. * y + 1.);
    }
    exit(3);
}

static void yields(unsigned n, size_t len, const double *restrict c,
                   const double *restrict p, double *restrict out) {
    size_t i = 0;
    for (; i + LANES <= len; i += LANES) {
        double y[LANES];
        for (int j = 0; j < LANES; j++) y[j] = c[i+j];
        for (int step = 0; step < 4; step++) {
            double q[LANES], df[LANES], ann[LANES], moment[LANES];
            for (int j = 0; j < LANES; j++)
                moment[j] = df[j] = ann[j] = q[j] = 1. / (1. + .5 * y[j]);
            unsigned k = 1;
            for (int b = 30 - __builtin_clz(n); b >= 0; b--) {
                for (int j = 0; j < LANES; j++) {
                    if (step < 3) moment[j] += df[j] * (moment[j] + k * ann[j]);
                    ann[j] *= 1. + df[j];
                    df[j] *= df[j];
                }
                k *= 2;
                if (n & (1u << b)) {
                    k++;
                    for (int j = 0; j < LANES; j++) {
                        df[j] *= q[j];
                        ann[j] += df[j];
                        if (step < 3) moment[j] += k * df[j];
                    }
                }
            }
            for (int j = 0; j < LANES; j++) {
                double diff = 100. * df[j] + 50. * c[i+j] * ann[j] - p[i+j];
                if (step < 3) {
                    double slope = 100. * n * df[j] + 50. * c[i+j] * moment[j];
                    y[j] += (2. + y[j]) * diff / slope;
                } else {
                    out[i+j] = c[i+j] >= 0. && p[i+j] > 0. && y[j] > -2.
                        && fabs(diff) <= 2e-14 * p[i+j] ? y[j] : solve(n, c[i+j], p[i+j]);
                }
            }
        }
    }
    for (; i < len; i++) out[i] = solve(n, c[i], p[i]);
}

static uint64_t now(void) {
    struct timespec t;
    clock_gettime(CLOCK_MONOTONIC, &t);
    return t.tv_sec * 1000000000ULL + t.tv_nsec;
}
static uint64_t word(FILE *in) {
    uint64_t v;
    if (fread(&v, sizeof v, 1, in) != 1) exit(1);
    return v;
}
static double *column(FILE *in, size_t n) {
    double *v = calloc(n, sizeof *v);
    if (!v || (in && fread(v, sizeof *v, n, in) != n)) exit(1);
    return v;
}
// Reusable barrier for Darwin, which lacks pthread_barrier_t.
enum { WORKERS = 6 };
static pthread_mutex_t mutex = PTHREAD_MUTEX_INITIALIZER;
static pthread_cond_t ready = PTHREAD_COND_INITIALIZER;
static unsigned waiting, generation;
static void barrier(void) {
    pthread_mutex_lock(&mutex);
    unsigned current = generation;
    if (++waiting == WORKERS + 1) {
        waiting = 0;
        generation++;
        pthread_cond_broadcast(&ready);
    } else {
        while (generation == current) pthread_cond_wait(&ready, &mutex);
    }
    pthread_mutex_unlock(&mutex);
}
typedef struct { Block *blocks; size_t start, count; } Group;
static void *worker(void *arg) {
    Group *group = arg;
    for (int inverse = 0; inverse <= 1; inverse++) {
        for (int run = 0; run < 10; run++) {
            barrier();
            for (size_t j = group->start; j < group->count; j += WORKERS) {
                Block *p = &group->blocks[j];
                if (inverse) yields(p->n, p->len, p->coupon, p->price, p->out[1]);
                else prices(p->n, p->len, p->coupon, p->yield, p->out[0]);
            }
            barrier();
        }
    }
    return NULL;
}
int main(int argc, char **argv) {
    if (argc != 3) return 1;
    FILE *in = fopen(argv[1], "rb"), *out = fopen(argv[2], "wb");
    if (!in || !out) return 1;
    size_t count = word(in);
    Block *blocks = calloc(count, sizeof *blocks);
    if (!blocks) return 1;
    for (size_t i = 0; i < count; i++) {
        Block *p = &blocks[i];
        uint64_t n = word(in);
        if (!n || n > UINT16_MAX) return 1;
        p->n = n;
        p->len = word(in);
        p->coupon = column(in, p->len);
        p->yield = column(in, p->len);
        p->price = column(in, p->len);
        p->out[0] = column(NULL, p->len);
        p->out[1] = column(NULL, p->len);
    }
    fclose(in);
    pthread_t threads[WORKERS];
    Group groups[WORKERS];
    for (size_t i = 0; i < WORKERS; i++) {
        groups[i] = (Group){blocks, i, count};
        if (pthread_create(&threads[i], NULL, worker, &groups[i])) return 1;
    }
    for (int run = 0; run < 20; run++) {
        uint64_t start = now();
        barrier();
        barrier();
        printf("%llu\n", (unsigned long long)(now()-start));
    }
    for (size_t i = 0; i < WORKERS; i++) pthread_join(threads[i], NULL);
    for (int inverse = 0; inverse <= 1; inverse++) {
        for (size_t j = 0; j < count; j++) {
            Block *p = &blocks[j];
            if (fwrite(p->out[inverse], sizeof(double), p->len, out) != p->len) return 1;
        }
    }
    for (size_t j = 0; j < count; j++) {
        free(blocks[j].coupon);
        free(blocks[j].yield);
        free(blocks[j].price);
        free(blocks[j].out[0]);
        free(blocks[j].out[1]);
    }
    free(blocks);
    return fclose(out) != 0;
}
