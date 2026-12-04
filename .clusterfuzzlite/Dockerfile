# ClusterFuzzLite build image for the cargo-fuzz target in fuzz/.
# The digest pins the OSS-Fuzz Rust builder used by ClusterFuzzLite v1.
FROM gcr.io/oss-fuzz-base/base-builder-rust@sha256:c331365fe4b5dd592f12b1401077e66f6cd6bd867f47040a5cdf6206ca2d33ae

# ClusterFuzzLite copies the checkout during the build, so take it from $SRC.
COPY . $SRC/pyngo
WORKDIR $SRC/pyngo
COPY .clusterfuzzlite/build.sh $SRC/
