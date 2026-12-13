#include "lantern_capturer.h"

#include <wrl/client.h>

#include <atomic>
#include <chrono>
#include <thread>
#include <vector>

#include "nv12_converter.h"

using Microsoft::WRL::ComPtr;

namespace {

constexpr auto kPollInterval = std::chrono::milliseconds(1000 / 60);

LanternCalls lantern{};

}  // namespace

void SetLanternCalls(const LanternCalls& calls) { lantern = calls; }

struct LanternCapturer::Impl {
  std::function<void()> closed;
  int64_t epoch = 0;

  FramePump pump;
  ComPtr<ID3D11Device> device;
  ComPtr<ID3D11DeviceContext> context;
  Nv12Converter converter;
  void* receiver = nullptr;
  std::vector<uint8_t> packed;
  std::atomic<bool> running{false};
  std::thread thread;

  void Loop() {
    auto next = std::chrono::steady_clock::now();
    while (running) {
      next += kPollInterval;
      ID3D11Texture2D* texture = nullptr;
      int32_t width = 0, height = 0;
      const int32_t got = lantern.frame(receiver, &texture, &width, &height);
      if (got < 0) {
        if (running && closed) closed();
        return;
      }
      if (got > 0 && converter.Convert(texture, width, height, packed)) {
        pump.Submit(packed, NowIn100ns() - epoch);
      }
      std::this_thread::sleep_until(next);
    }
  }
};

LanternCapturer::LanternCapturer() : impl_(std::make_unique<Impl>()) {}

LanternCapturer::~LanternCapturer() { Stop(); }

bool LanternCapturer::Start(const std::string& name, int width, int height, int bitrate_kbps, int64_t epoch_100ns, Sink sink,
                            std::function<void()> closed, bool alpha, int frame_rate) {
  Impl& state = *impl_;
  if (state.running || !lantern.open || name.empty()) return false;
  state.closed = std::move(closed);
  state.epoch = epoch_100ns;
  const int out_width = StreamSide(width);
  const int out_height = StreamSide(height);
  if (!CreateCaptureDevice(state.device, state.context) ||
      !(state.receiver = lantern.open(name.c_str(), state.device.Get())) ||
      !state.converter.Open(state.device.Get(), state.context.Get(), out_width, out_height, frame_rate, alpha, true) ||
      !state.pump.Start(out_width, alpha ? out_height * 2 : out_height, bitrate_kbps, epoch_100ns, std::move(sink), frame_rate)) {
    Stop();
    return false;
  }
  state.running = true;
  state.thread = std::thread([&state] { state.Loop(); });
  return true;
}

void LanternCapturer::Stop() {
  Impl& state = *impl_;
  state.running = false;
  if (state.thread.joinable()) state.thread.join();
  state.pump.Stop();
  if (state.receiver) {
    lantern.close(state.receiver);
    state.receiver = nullptr;
  }
  state.converter.Close();
  state.context.Reset();
  state.device.Reset();
}

void LanternCapturer::RequestKeyframe() { impl_->pump.RequestKeyframe(); }

void LanternCapturer::SetBitrate(int bitrate_kbps) { impl_->pump.SetBitrate(bitrate_kbps); }
