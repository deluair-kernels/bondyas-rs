#define _POSIX_C_SOURCE 200809L
#include <math.h>
#include <stdio.h>
#include <time.h>

static double price(double y, const double *cash, const double *years) {
    double rate = 2 * log1p(y / 2), sum = 0, correction = 0;
    for (int i = 0; i < 20; i++) {
        double x = cash[i] * exp(-rate * years[i]);
        double t = sum + x;
        correction += fabs(sum) >= fabs(x) ? (sum - t) + x : (x - t) + sum;
        sum = t;
    }
    return sum + correction;
}

static long long now(void) {
    struct timespec t;
    clock_gettime(CLOCK_MONOTONIC, &t);
    return t.tv_sec * 1000000000LL + t.tv_nsec;
}

int main(void) {
    static double rates[50000];
    double cash[20], years[20];
    for (int i = 0; i < 50000; i++) rates[i] = i * 0.000002 - 0.01;
    for (int i = 0; i < 20; i++) {
        cash[i] = i == 19 ? 102.5 : 2.5;
        years[i] = (i + 1) / 2.0;
    }
    for (int run = 0; run < 8; run++) {
        long long start = now();
        double total = 0;
        for (int i = 0; i < 50000; i++) total += price(rates[i], cash, years);
        printf("%lld %.17g\n", now() - start, total);
    }
}
