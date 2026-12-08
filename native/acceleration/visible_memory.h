#ifndef ASTERION_VISIBLE_ACCELERATOR_MEMORY_H
#define ASTERION_VISIBLE_ACCELERATOR_MEMORY_H
#include "asterion_accel.h"
#include <algorithm>
#include <array>
#include <cstddef>
#include <cstdint>
#include <cstring>
#include <memory>
#include <mutex>

namespace ast {
// Host-visible Vulkan allocations and QNN client/cache buffers have a real
// cross-thread lifetime even when a caller abandons publication. Driver-
// internal allocations remain opaque and are not represented by this counter.
struct VisibleDispatch;
struct VisibleState {
    std::mutex mutex;
    uint64_t bytes=0;
    std::array<VisibleDispatch*,64> active{};
};
inline VisibleState& visible_state(){
    // A vendor callback can release its final retained buffer after a
    // requesting thread has exited. The counter outlives thread-local caches.
    static VisibleState* state=new VisibleState();
    return *state;
}
struct VisibleDispatch {
    uint64_t ceiling=0,peak=0;
    size_t slot=64;
    AstReceiptV1* receipt;
    explicit VisibleDispatch(AstReceiptV1* output):receipt(output){}
    VisibleDispatch(const VisibleDispatch&)=delete;
    VisibleDispatch& operator=(const VisibleDispatch&)=delete;
    bool enter(uint64_t maximum){
        auto& state=visible_state();std::lock_guard<std::mutex> lock(state.mutex);
        if(slot<state.active.size()||state.bytes>maximum)return false;
        for(size_t i=0;i<state.active.size();++i)if(!state.active[i]){
            ceiling=maximum;peak=state.bytes;slot=i;state.active[i]=this;return true;
        }
        return false;
    }
    ~VisibleDispatch(){
        if(slot>=64)return;
        auto& state=visible_state();std::lock_guard<std::mutex> lock(state.mutex);
        if(receipt)receipt->allocated_bytes=std::max(receipt->allocated_bytes,peak);
        state.active[slot]=nullptr;
    }
};
inline bool reserve_visible(uint64_t bytes,uint64_t maximum){
    auto& state=visible_state();std::lock_guard<std::mutex> lock(state.mutex);
    for(const auto* call:state.active)if(call)maximum=std::min(maximum,call->ceiling);
    if(bytes>maximum||state.bytes>maximum-bytes)return false;
    state.bytes+=bytes;
    for(auto* call:state.active)if(call)call->peak=std::max(call->peak,state.bytes);
    return true;
}
inline void release_visible(uint64_t bytes){
    if(bytes==0)return;
    auto& state=visible_state();std::lock_guard<std::mutex> lock(state.mutex);
    // Do not lower the counter on an impossible underflow.
    if(bytes<=state.bytes)state.bytes-=bytes;
}
class VisibleAllocation {
    uint64_t held=0;
public:
    VisibleAllocation()=default;
    VisibleAllocation(const VisibleAllocation&)=delete;
    VisibleAllocation& operator=(const VisibleAllocation&)=delete;
    bool reserve(uint64_t bytes,uint64_t maximum){
        if(held||!reserve_visible(bytes,maximum))return false;
        held=bytes;return true;
    }
    void reset(){release_visible(held);held=0;}
    ~VisibleAllocation(){reset();}
};
class ImportedCache {
    VisibleAllocation held;
    std::unique_ptr<uint8_t[]> bytes;
    size_t length=0;
public:
    const uint8_t* data()const{return bytes.get();}
    size_t size()const{return length;}
    void clear(){bytes.reset();length=0;held.reset();}
    int replace(const void* input,uint64_t extent){
        static constexpr uint64_t cache_limit=64ull<<20;
        if(extent>cache_limit||extent>SIZE_MAX||(!input&&extent))return AST_LIMIT;
        clear();if(extent==0)return AST_OK;
        if(!held.reserve(extent,cache_limit))return AST_LIMIT;
        try{
            bytes.reset(new uint8_t[static_cast<size_t>(extent)]);
            std::memcpy(bytes.get(),input,static_cast<size_t>(extent));
            length=static_cast<size_t>(extent);
        }catch(...){clear();throw;}
        return AST_OK;
    }
};
}
#endif
