// Scratch: the C++ OTFFT's TwoPhase pass (otfft_twophase.h, Pass<LOGN, LOGM, C, false>::run) copied with a switch that
// skips one phase, and a timer on thread 0 that splits the time of a full run at the barrier.
// Usage: phase LOG2N(19) PHASE(0 both, 1, 2) SECONDS; threads from OMP_NUM_THREADS. Buffers 64-byte aligned.
#include "otfft_types.h"
#include "otfft_misc.h"
#include "otfft.h"
#include "otfft_platform.h"
#include "otfft_avx2.h"
#include "otfft_twophase.h"
#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <omp.h>
#include <vector>

using namespace OTFFT_NAMESPACE;
using namespace OTFFT_NAMESPACE::OTFFT_TwoPhase;

static double split1 = 0, split2 = 0;

template <int LOGN, int LOGM, int CC> static void pass(const Context& cx, complex_vector x, complex_vector y, int phase) {
    constexpr int M = 1 << LOGM, N = 1 << LOGN, R = N / M, C = CC;
    const complex_t* const src = x;
    static const bool notw = getenv("OTFFT_NOTW") != nullptr;
#pragma omp parallel
    {
        const int t = omp_get_thread_num();
#ifdef FRESH_TILES
        // as otfft-rs: two tiles allocated and zeroed by each thread on every call
        std::vector<complex_t> fresh1(cx.tile_size), fresh2(cx.tile_size);
        complex_t* const t1 = fresh1.data();
        complex_t* const t2 = fresh2.data();
#else
        complex_t* const t1 = cx.tiles + 2 * size_t(t) * cx.tile_size;
        complex_t* const t2 = t1 + cx.tile_size;
#endif
        const double a = t == 0 ? omp_get_wtime() : 0;
        if (phase != 2) {
#pragma omp for schedule(static) nowait
            for (int r0 = 0; r0 < R; r0 += C) {
                for (int m = 0; m < M; m++) std::memcpy(t1 + size_t(m) * C, src + size_t(R) * m + r0, C * sizeof(complex_t));
                if (!getenv("OTFFT_NOFFT")) Kernel<M, C, false>::run(t1, t2, cx.W1);
                for (int k = 0; k < M; k++) storeRow<C>(y + size_t(k) * R + r0, t1 + size_t(k) * C, false);
            }
        }
#pragma omp barrier
        const double b = t == 0 ? omp_get_wtime() : 0;
        if (phase != 1) {
#pragma omp for schedule(static) nowait
            for (int k0 = 0; k0 < M; k0 += C) {
                for (int bb = 0; bb < C; bb++) {
                    const complex_t* const row = y + size_t(k0 + bb) * R;
                    const long long k = k0 + bb;
                    if (notw) { for (int r = 0; r < R; r++) t1[bb + size_t(C) * r] = row[r]; continue; }
                    for (int r = 0; r < R; r++) {
                        const long long e = (static_cast<long long>(r) * k) & (N - 1);
                        complex_t w = cmul(cx.hi[e >> LOGM], cx.lo[e & (M - 1)]);
                        t1[bb + size_t(C) * r] = cmul(row[r], w);
                    }
                }
                if (!getenv("OTFFT_NOFFT")) Kernel<R, C, false>::run(t1, t2, cx.W2);
                for (int q = 0; q < R; q++) storeRow<C>(x + size_t(k0) + size_t(q) * M, t1 + size_t(q) * C, false);
            }
        }
#pragma omp barrier
        if (t == 0) { split1 += b - a; split2 += omp_get_wtime() - b; }
    }
}

int main(int argc, char** argv) {
    const int logn = std::atoi(argv[1]), phase = std::atoi(argv[2]);
    const double secs = std::atof(argv[3]);
    if (logn != 19) return 1;
    constexpr int LOGN = 19, LOGM = 10, C = 4, N = 1 << LOGN, M = 1 << LOGM, R = N / M;
    const int nt = omp_get_max_threads();
    Context cx{};
    complex_t* W1 = (complex_t*)aligned_alloc(64, 2 * M * C * sizeof(complex_t));
    complex_t* W2 = (complex_t*)aligned_alloc(64, 2 * R * C * sizeof(complex_t));
    OTFFT_MISC::init_Wt(8, M * C, W1);
    OTFFT_MISC::init_Wt(8, R * C, W2);
    std::vector<complex_t> lo(M), hi(R);
    for (int i = 0; i < M; i++) lo[i] = complex_t(std::cos(-2 * M_PI * i / N), std::sin(-2 * M_PI * i / N));
    for (int j = 0; j < R; j++) hi[j] = complex_t(std::cos(-2 * M_PI * double(j) * M / N), std::sin(-2 * M_PI * double(j) * M / N));
    cx.W1 = W1; cx.W2 = W2; cx.lo = lo.data(); cx.hi = hi.data();
    cx.tile_size = size_t(M * C > R * C ? M * C : R * C);
    cx.ntiles = nt;
    cx.tiles = (complex_t*)aligned_alloc(64, 2 * size_t(nt) * cx.tile_size * sizeof(complex_t));
    complex_t* x = (complex_t*)aligned_alloc(64, N * sizeof(complex_t));
    complex_t* y = (complex_t*)aligned_alloc(64, N * sizeof(complex_t));
    for (int i = 0; i < N; i++) { x[i] = complex_t((i % 7) * 1e-3, (i % 5) * 1e-3); y[i] = x[i]; }
    long calls = 0;
    const double t0 = omp_get_wtime();
    while (omp_get_wtime() - t0 < secs) {
        pass<LOGN, LOGM, C>(cx, x, y, phase);
        // keep the values finite: the unscaled transform grows them by up to N per call
        if (++calls % 64 == 0) for (int i = 0; i < N; i++) x[i] = complex_t((i % 7) * 1e-3, (i % 5) * 1e-3);
    }
    const double el = omp_get_wtime() - t0;
    std::printf("cpp 2^%d phase %d %d threads: %.1f us per call (thread 0: phase 1 %.1f us, phase 2 %.1f us)\n", logn, phase, nt,
                el * 1e6 / calls, split1 * 1e6 / calls, split2 * 1e6 / calls);
}
