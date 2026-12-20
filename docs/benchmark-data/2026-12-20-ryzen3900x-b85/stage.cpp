// Scratch: each middle stage of the C++ OTFFT's AVX2 Dif8 alone (fwdcore<n, s>), placed as mid_probe.rs:
// x on a page + DOFF bytes, y GAP values after x's end. Usage: stage DOFF GAP
#include "otfft_types.h"
#include "otfft_misc.h"
#include "otfft.h"
#include "otfft_platform.h"
#include "otfft_avx2.h"
#include "otfft_avxdif8.h"
#include <chrono>
#include <cstdio>
#include <cstdlib>
#include <vector>

using namespace OTFFT_NAMESPACE;
using namespace OTFFT_NAMESPACE::OTFFT_AVXDIF8;

template <class F> static void run(const char* name, F f, complex_t* x, complex_t* y, const complex_t* W, int total) {
    for (int dir = 0; dir < 2; dir++) {
        auto t0 = std::chrono::steady_clock::now();
        long calls = 0;
        double el = 0;
        do {
            for (int i = 0; i < 16; i++) { if (dir == 0) f(x, y, W); else f(y, x, W); }
            calls += 16;
            el = std::chrono::duration<double>(std::chrono::steady_clock::now() - t0).count();
        } while (el < 0.3);
        double ns = el * 1e9 / calls;
        std::printf("2^15 %s %s: %.1f us, %.2f ns/value\n", name, dir ? "y->x" : "x->y", ns / 1000, ns / total);
    }
}

int main(int argc, char** argv) {
    const int total = 1 << 15;
    size_t doff = std::atoi(argv[1]), gap = std::atoi(argv[2]);
    std::vector<complex_t> W(2 * total);
    OTFFT_MISC::init_Wt(8, total, W.data());
    char* raw = (char*)aligned_alloc(4096, (2 * total + 8192) * sizeof(complex_t));
    complex_t* x = (complex_t*)(raw + doff);
    complex_t* y = x + total + gap;
    for (int i = 0; i < total; i++) { x[i] = complex_t(0.5, 0.25); y[i] = x[i]; }
    run("n=4096 s=8", fwdcore<4096, 8>(), x, y, W.data(), total);
    run("n=512 s=64", fwdcore<512, 64>(), x, y, W.data(), total);
    run("n=64 s=512", fwdcore<64, 512>(), x, y, W.data(), total);
}
