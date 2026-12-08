// Future source-only fixture. No driver device, vendor library, or product execution
// is needed to exercise the shared host-visible residency policy.
#include "visible_memory.h"
#include <cassert>

int main(){
    ast::VisibleAllocation cached;
    assert(cached.reserve(30,100));
    AstReceiptV1 low_receipt{},high_receipt{};
    {
        ast::VisibleDispatch low(&low_receipt),high(&high_receipt);
        assert(low.enter(70));assert(high.enter(100));
        ast::VisibleAllocation scratch;
        assert(!scratch.reserve(41,100)); // stricter live call still owns the ceiling
        assert(scratch.reserve(40,100));
    }
    assert(low_receipt.allocated_bytes==70 && high_receipt.allocated_bytes==70);
    cached.reset();

    // Simulate cancellation: result was withheld, but the callback retains
    // real client memory independently of the cache and synchronous call.
    auto in_flight=std::make_shared<ast::VisibleAllocation>();
    assert(in_flight->reserve(80,100));
    auto callback=in_flight;in_flight.reset();
    AstReceiptV1 cancelled_receipt{};
    ast::VisibleDispatch next(&cancelled_receipt);
    assert(!next.enter(70));
    callback.reset();
    assert(next.enter(70));
    ast::ImportedCache cache;
    uint8_t bytes[64]{};
    assert(cache.replace(bytes,sizeof(bytes))==AST_OK);
    ast::VisibleAllocation output;
    assert(!output.reserve(7,70));
    cache.clear();assert(output.reserve(7,70));
}
