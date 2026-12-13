#pragma once

#include <d3d11.h>

#include <cstdint>
#include <functional>
#include <memory>
#include <string>

#include "frame_pump.h"
#include "frame_source.h"

// Lantern is a Rust library, so the hub hands its receiver over as these calls.
struct LanternCalls {
  void* (*open)(const char* name, ID3D11Device* device);
  // 1 with a new frame in `texture`, 0 without one, -1 once the sender has stopped.
  int32_t (*frame)(void* receiver, ID3D11Texture2D** texture, int32_t* width, int32_t* height);
  void (*close)(void* receiver);
};

void SetLanternCalls(const LanternCalls& calls);

// A Lantern sender on this PC, read on the hub's own device and fitted into the size asked for. Its frames are premultiplied.
class LanternCapturer : public FrameSource {
 public:
  using Sink = H264Encoder::Sink;

  LanternCapturer();
  ~LanternCapturer() override;

  LanternCapturer(const LanternCapturer&) = delete;
  LanternCapturer& operator=(const LanternCapturer&) = delete;

  // `closed` is called from another thread when the sender stops. With `alpha` the stream is twice as tall, see Nv12Converter.
  bool Start(const std::string& name, int width, int height, int bitrate_kbps, int64_t epoch_100ns, Sink sink,
             std::function<void()> closed, bool alpha, int frame_rate);
  void Stop() override;
  void RequestKeyframe() override;
  void SetBitrate(int bitrate_kbps) override;

 private:
  struct Impl;
  std::unique_ptr<Impl> impl_;
};
