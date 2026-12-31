#!/bin/sh
# Builds libtesseract.so for Android and fetches the language models (about 215 MB). Needs git, cmake, curl, ANDROID_NDK_HOME.
set -eu
cd "$(dirname "$0")/.."
ROOT=$PWD
W=$ROOT/target/native
mkdir -p "$W"
[ -d "$W/leptonica" ] || git clone --depth 1 -b 1.85.0 https://github.com/DanBloomberg/leptonica "$W/leptonica"
# 5.5.0 silently dropped a whole line of an Arabic page that 5.3.4 reads.
[ -d "$W/tesseract-5.3.4" ] || git clone --depth 1 -b 5.3.4 https://github.com/tesseract-ocr/tesseract "$W/tesseract-5.3.4"
# Apache-2.0; Tesseract needs it on Android.
[ -d "$W/cpu_features" ] || git clone --depth 1 -b v0.9.0 https://github.com/google/cpu_features "$W/cpu_features"
[ "${1:-}" = --models ] || for ABI in arm64-v8a x86_64; do
  set -- -DCMAKE_TOOLCHAIN_FILE="$ANDROID_NDK_HOME/build/cmake/android.toolchain.cmake" \
    -DANDROID_ABI=$ABI -DANDROID_PLATFORM=android-26 -DANDROID_STL=c++_static -DCMAKE_BUILD_TYPE=Release
  P=$W/install/$ABI
  cmake -S "$W/leptonica" -B "$W/build/lept-$ABI" "$@" -DCMAKE_INSTALL_PREFIX="$P" -DBUILD_SHARED_LIBS=OFF \
    -DBUILD_PROG=OFF -DENABLE_GIF=OFF -DENABLE_JPEG=OFF -DENABLE_PNG=OFF -DENABLE_TIFF=OFF \
    -DENABLE_ZLIB=OFF -DENABLE_WEBP=OFF -DENABLE_OPENJPEG=OFF
  cmake --build "$W/build/lept-$ABI" --target install -j 2
  cmake -S "$W/cpu_features" -B "$W/build/cpuf-$ABI" "$@" -DCMAKE_INSTALL_PREFIX="$P" -DBUILD_SHARED_LIBS=OFF \
    -DBUILD_TESTING=OFF -DCMAKE_INSTALL_LIBDIR=lib -DCMAKE_POSITION_INDEPENDENT_CODE=ON
  cmake --build "$W/build/cpuf-$ABI" --target install -j 2
  cmake -S "$W/tesseract-5.3.4" -B "$W/build/tess534-$ABI" "$@" -DCMAKE_INSTALL_PREFIX="$P" -DBUILD_SHARED_LIBS=ON \
    -DLeptonica_DIR="$P/lib/cmake/leptonica" \
    -DCpuFeaturesNdkCompat_DIR="$P/lib/cmake/CpuFeaturesNdkCompat" -DCMAKE_FIND_ROOT_PATH_MODE_PACKAGE=BOTH \
    -DBUILD_TRAINING_TOOLS=OFF -DDISABLE_CURL=ON -DDISABLE_ARCHIVE=ON -DDISABLE_TIFF=ON -DLEPT_TIFF_RESULT=1 -DOPENMP_BUILD=OFF
  cmake --build "$W/build/tess534-$ABI" --target install -j 2
  mkdir -p "$ROOT/android/app/src/main/jniLibs/$ABI"
  cp "$P/lib/libtesseract.so" "$ROOT/android/app/src/main/jniLibs/$ABI/"
done
A=$ROOT/android/app/src/main/assets/tessdata
mkdir -p "$A"
# Apache-2.0
for L in osd ara fas urd eng spa rus por que hat chi_sim chi_tra hin ben jpn kor fra deu tur vie tha; do
  [ -f "$A/$L.traineddata" ] && continue
  curl -fL -o "$A/$L.part" "https://github.com/tesseract-ocr/tessdata_best/raw/4.1.0/$L.traineddata"
  mv "$A/$L.part" "$A/$L.traineddata"
done
