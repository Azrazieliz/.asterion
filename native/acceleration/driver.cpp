// Actual Android Vulkan dispatch. Only generic algebra crosses this boundary.
// API references: https://docs.vulkan.org/tutorial/latest/11_Compute_Shader.html
// and the official QNN headers used by qnn.cpp; no private ABI replicas.
#include "asterion_accel.h"
#include "visible_memory.h"
#include <vulkan/vulkan.h>
#include <algorithm>
#include <array>
#include <android/thermal.h>
#include <dlfcn.h>
#include <cstdio>
#include <cstdlib>
#include <sys/sysinfo.h>
#include <sys/system_properties.h>
#include <unistd.h>
#include <atomic>
#include <chrono>
#include <cstring>
#include <limits>
#include <memory>
#include <stdexcept>
#include <string>
#include <vector>
#include "driver_fingerprint.h"
#include "tensor_spv.h"  // Produced by the future authorized build from tensor.comp.

namespace ast {
using Clock=std::chrono::steady_clock;
uint64_t nanos(){return std::chrono::duration_cast<std::chrono::nanoseconds>(Clock::now().time_since_epoch()).count();}
struct Failure:std::runtime_error{int status;Failure(int s,const char*m):runtime_error(m),status(s){}};
static void vkcheck(VkResult r,const char*where){if(r!=VK_SUCCESS)throw Failure(r==VK_ERROR_DEVICE_LOST?AST_DEVICE_LOST:(r==VK_ERROR_OUT_OF_HOST_MEMORY||r==VK_ERROR_OUT_OF_DEVICE_MEMORY?AST_LIMIT:AST_UNAVAILABLE),where);}
std::atomic<uint32_t> thermal{UINT32_MAX};
// API 30 thermal functions are dynamically resolved so this SDK still loads
// on older compatible hosts; unavailable observation is kept distinct.
struct ThermalMonitor {
    void*library=nullptr;AThermalManager*manager=nullptr;
    AThermalManager*(*acquire)()=nullptr;void(*release)(AThermalManager*)=nullptr;
    AThermalStatus(*read)(AThermalManager*)=nullptr;
    ThermalMonitor(){library=dlopen("libandroid.so",RTLD_NOW|RTLD_LOCAL);if(library){acquire=reinterpret_cast<decltype(acquire)>(dlsym(library,"AThermal_acquireManager"));release=reinterpret_cast<decltype(release)>(dlsym(library,"AThermal_releaseManager"));read=reinterpret_cast<decltype(read)>(dlsym(library,"AThermal_getCurrentThermalStatus"));if(acquire&&release&&read)manager=acquire();}}
    ~ThermalMonitor(){if(manager)release(manager);if(library)dlclose(library);}
    uint32_t poll(){if(manager){int status=int(read(manager));if(status>=0&&status<=6)thermal.store(uint32_t(status));}return thermal.load();}
};
static ThermalMonitor thermal_monitor;
uint32_t thermal_status(){return thermal_monitor.poll();}
static bool hot(uint32_t status,uint32_t threshold){return status<=6&&status>=threshold;}
static void hardware_identity(char*destination,size_t capacity){
    std::string identity;bool model=false,soc=false;
    for(const char*name:{"ro.soc.manufacturer","ro.soc.model","ro.board.platform","ro.product.device","ro.product.model"}){
        char value[PROP_VALUE_MAX]{};int n=__system_property_get(name,value);if(n<=0)continue;
        if(std::strcmp(name,"ro.product.model")==0)model=true;if(std::strcmp(name,"ro.soc.model")==0||std::strcmp(name,"ro.board.platform")==0)soc=true;
        identity+=name;identity+='=';identity.append(value,size_t(n));identity+='\n';
    }
    // Unknown or truncated hardware identity cannot grant a numerical bypass.
    if(model&&soc&&identity.size()<capacity)std::memcpy(destination,identity.c_str(),identity.size()+1);
}
static uint64_t process_rss(){FILE*file=std::fopen("/proc/self/statm","r");if(!file)return 0;unsigned long pages=0,resident=0;int found=std::fscanf(file,"%lu %lu",&pages,&resident);std::fclose(file);long size=sysconf(_SC_PAGESIZE);if(found!=2||size<=0||resident>UINT64_MAX/uint64_t(size))return 0;return resident*uint64_t(size);}
static uint64_t available_memory(){uint64_t available=0,total=0;
    return asterion_accel_system_memory_v1(&available,&total)==AST_OK?available:0;}

static void cancelled(const AstDispatchV1&r){if(r.cancelled&&r.cancelled(r.cancellation))throw Failure(AST_CANCELLED,"cancelled before result promotion");if(hot(thermal_status(),4))throw Failure(AST_THERMAL,"Android reports critical thermal pressure; checkpoint required");}
static uint64_t checked_add(uint64_t a,uint64_t b){if(a>UINT64_MAX-b)throw Failure(AST_LIMIT,"native allocation overflow");return a+b;}
static VKAPI_ATTR void* VKAPI_CALL allocate_vulkan(void*,size_t bytes,size_t alignment,VkSystemAllocationScope){
    try{return allocate_host_block(bytes,alignment);}catch(...){return nullptr;}
}
static VKAPI_ATTR void* VKAPI_CALL reallocate_vulkan(void*,void* old,size_t bytes,size_t alignment,VkSystemAllocationScope){
    try{return reallocate_host_block(old,bytes,alignment);}catch(...){return nullptr;}
}
static VKAPI_ATTR void VKAPI_CALL free_vulkan(void*,void* memory){free_host_block(memory);}
static const VkAllocationCallbacks host_allocator{nullptr,allocate_vulkan,reallocate_vulkan,free_vulkan,nullptr,nullptr};
struct Buffer {VkBuffer handle=VK_NULL_HANDLE;VkDeviceMemory memory=VK_NULL_HANDLE;void*mapped=nullptr;VkDeviceSize size=0,allocation=0;bool coherent=false,initialized=false;};
class Vulkan {
    VkInstance instance=VK_NULL_HANDLE;VkPhysicalDevice physical=VK_NULL_HANDLE;VkDevice device=VK_NULL_HANDLE;
    VkQueue queue=VK_NULL_HANDLE;uint32_t family=0;VkPhysicalDeviceProperties props{};VkPhysicalDeviceMemoryProperties memories{};
    VkDescriptorSetLayout layout=VK_NULL_HANDLE;VkPipelineLayout pipeline_layout=VK_NULL_HANDLE;VkShaderModule shader=VK_NULL_HANDLE;
    VkPipelineCache cache=VK_NULL_HANDLE;VkPipeline pipeline=VK_NULL_HANDLE;VkDescriptorPool descriptor_pool=VK_NULL_HANDLE;VkDescriptorSet descriptors=VK_NULL_HANDLE;
    VkCommandPool command_pool=VK_NULL_HANDLE;VkCommandBuffer commands=VK_NULL_HANDLE;VkFence fence=VK_NULL_HANDLE;std::array<Buffer,8> buffers{};
    bool busy=false,memory_budget=false;ImportedCache imported;
    void heap_admit(uint32_t heap,uint64_t requested){
#ifdef VK_EXT_memory_budget
        if(memory_budget){
            VkPhysicalDeviceMemoryBudgetPropertiesEXT budget{VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_MEMORY_BUDGET_PROPERTIES_EXT};
            VkPhysicalDeviceMemoryProperties2 view{VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_MEMORY_PROPERTIES_2,&budget};
            vkGetPhysicalDeviceMemoryProperties2(physical,&view);
            const auto maximum=budget.heapBudget[heap],used=budget.heapUsage[heap];
            if(maximum&&(used>maximum||requested>maximum-used))throw Failure(AST_LIMIT,"Vulkan driver reports insufficient heap headroom");
        }
#else
        (void)heap;(void)requested;
#endif
    }
    void destroy(Buffer&b){if(!device)return;if(b.mapped)vkUnmapMemory(device,b.memory);if(b.handle)vkDestroyBuffer(device,b.handle,&host_allocator);if(b.memory)vkFreeMemory(device,b.memory,&host_allocator);release_visible(b.allocation);b=Buffer{};}
    void reset(){if(device){if(busy)vkDeviceWaitIdle(device);for(auto&b:buffers)destroy(b);if(fence)vkDestroyFence(device,fence,&host_allocator);if(command_pool)vkDestroyCommandPool(device,command_pool,&host_allocator);if(descriptor_pool)vkDestroyDescriptorPool(device,descriptor_pool,&host_allocator);if(pipeline)vkDestroyPipeline(device,pipeline,&host_allocator);if(cache)vkDestroyPipelineCache(device,cache,&host_allocator);if(shader)vkDestroyShaderModule(device,shader,&host_allocator);if(pipeline_layout)vkDestroyPipelineLayout(device,pipeline_layout,&host_allocator);if(layout)vkDestroyDescriptorSetLayout(device,layout,&host_allocator);vkDestroyDevice(device,&host_allocator);}if(instance)vkDestroyInstance(instance,&host_allocator);
        instance=VK_NULL_HANDLE;physical=VK_NULL_HANDLE;device=VK_NULL_HANDLE;queue=VK_NULL_HANDLE;layout=VK_NULL_HANDLE;pipeline_layout=VK_NULL_HANDLE;shader=VK_NULL_HANDLE;cache=VK_NULL_HANDLE;pipeline=VK_NULL_HANDLE;descriptor_pool=VK_NULL_HANDLE;descriptors=VK_NULL_HANDLE;command_pool=VK_NULL_HANDLE;commands=VK_NULL_HANDLE;fence=VK_NULL_HANDLE;busy=false;memory_budget=false;}
    uint64_t allocated()const{uint64_t n=0;for(auto&b:buffers)n=checked_add(n,b.allocation);return n;}
    void allocation(Buffer&b,VkDeviceSize bytes,uint64_t maximum){
        bytes=std::max<VkDeviceSize>(bytes,4);if(bytes>props.limits.maxStorageBufferRange)throw Failure(AST_UNSUPPORTED,"tensor requires smaller admitted native tiles than Vulkan storage range");
        // A failed bind/map must never leave a reusable, merely sized buffer.
        if(b.handle&&b.memory&&b.mapped&&b.size>=bytes&&allocated()<=maximum)return;destroy(b);
        try{
        VkBufferCreateInfo info{VK_STRUCTURE_TYPE_BUFFER_CREATE_INFO};info.size=bytes;info.usage=VK_BUFFER_USAGE_STORAGE_BUFFER_BIT;info.sharingMode=VK_SHARING_MODE_EXCLUSIVE;
        vkcheck(vkCreateBuffer(device,&info,&host_allocator,&b.handle),"vkCreateBuffer");VkMemoryRequirements need{};vkGetBufferMemoryRequirements(device,b.handle,&need);
        if(checked_add(allocated(),need.size)>maximum)throw Failure(AST_LIMIT,"Vulkan persistent buffer residency exceeds invocation grant");
        uint32_t type=UINT32_MAX;for(uint32_t i=0;i<memories.memoryTypeCount;++i){auto flags=memories.memoryTypes[i].propertyFlags;
            if((need.memoryTypeBits&(1u<<i))&&(flags&VK_MEMORY_PROPERTY_HOST_VISIBLE_BIT)){if(type==UINT32_MAX)type=i;if(flags&VK_MEMORY_PROPERTY_HOST_COHERENT_BIT){type=i;break;}}}
        if(type==UINT32_MAX)throw Failure(AST_UNSUPPORTED,"no host-visible Vulkan storage memory");
        heap_admit(memories.memoryTypes[type].heapIndex,need.size);
        VkMemoryAllocateInfo alloc{VK_STRUCTURE_TYPE_MEMORY_ALLOCATE_INFO};alloc.allocationSize=need.size;alloc.memoryTypeIndex=type;
        if(!reserve_visible(need.size,maximum))throw Failure(AST_LIMIT,"combined visible Vulkan/HTP/cache residency exceeds active grant");
        b.allocation=need.size;
        VkDeviceMemory memory=VK_NULL_HANDLE;vkcheck(vkAllocateMemory(device,&alloc,&host_allocator,&memory),"vkAllocateMemory");
        b.memory=memory;b.size=bytes;
        vkcheck(vkBindBufferMemory(device,b.handle,b.memory,0),"vkBindBufferMemory");vkcheck(vkMapMemory(device,b.memory,0,VK_WHOLE_SIZE,0,&b.mapped),"vkMapMemory");
        b.coherent=(memories.memoryTypes[type].propertyFlags&VK_MEMORY_PROPERTY_HOST_COHERENT_BIT)!=0;
        }catch(...){destroy(b);throw;}
    }
    void flush(Buffer&b){if(b.coherent)return;VkMappedMemoryRange range{VK_STRUCTURE_TYPE_MAPPED_MEMORY_RANGE};range.memory=b.memory;range.offset=0;range.size=VK_WHOLE_SIZE;vkcheck(vkFlushMappedMemoryRanges(device,1,&range),"vkFlushMappedMemoryRanges");}
    void upload(Buffer&b,const void*data,size_t bytes,AstReceiptV1&receipt){
        if(!b.initialized||std::memcmp(b.mapped,data,bytes)!=0){std::memcpy(b.mapped,data,bytes);receipt.transfer_bytes+=bytes;flush(b);b.initialized=true;}else ++receipt.cache_hits;
    }
    void start(uint64_t ceiling){
        if(device)return;
        try{
        VkApplicationInfo application{VK_STRUCTURE_TYPE_APPLICATION_INFO};application.pApplicationName="Asterion generic numerical runtime";application.apiVersion=VK_API_VERSION_1_1;
        VkInstanceCreateInfo create{VK_STRUCTURE_TYPE_INSTANCE_CREATE_INFO};create.pApplicationInfo=&application;vkcheck(vkCreateInstance(&create,&host_allocator,&instance),"vkCreateInstance");
        uint32_t count=0;vkcheck(vkEnumeratePhysicalDevices(instance,&count,nullptr),"vkEnumeratePhysicalDevices");if(!count)throw Failure(AST_UNAVAILABLE,"no Vulkan device");
        VisibleAllocation inventory;
        if(!inventory.reserve(uint64_t(count)*sizeof(VkPhysicalDevice),ceiling))throw Failure(AST_LIMIT,"Vulkan physical device inventory");
        auto devices=std::make_unique<VkPhysicalDevice[]>(count);vkcheck(vkEnumeratePhysicalDevices(instance,&count,devices.get()),"vkEnumeratePhysicalDevices");
        for(uint32_t index=0;index<count;++index){auto candidate=devices[index];VkPhysicalDeviceProperties p{};vkGetPhysicalDeviceProperties(candidate,&p);
            // A CPU Vulkan implementation is not GPU acceleration and is never
            // admitted under this backend name.
            if(p.deviceType!=VK_PHYSICAL_DEVICE_TYPE_INTEGRATED_GPU&&p.deviceType!=VK_PHYSICAL_DEVICE_TYPE_DISCRETE_GPU)continue;
            uint32_t n=0;vkGetPhysicalDeviceQueueFamilyProperties(candidate,&n,nullptr);if(!n)continue;
            VisibleAllocation family_inventory;
            if(!family_inventory.reserve(uint64_t(n)*sizeof(VkQueueFamilyProperties),ceiling))throw Failure(AST_LIMIT,"Vulkan queue family inventory");
            auto families=std::make_unique<VkQueueFamilyProperties[]>(n);vkGetPhysicalDeviceQueueFamilyProperties(candidate,&n,families.get());
            for(uint32_t i=0;i<n;++i)if(families[i].queueCount&&(families[i].queueFlags&VK_QUEUE_COMPUTE_BIT)){physical=candidate;family=i;props=p;break;}if(physical)break;}
        devices.reset();inventory.reset();
        if(!physical)throw Failure(AST_UNAVAILABLE,"no hardware Vulkan compute queue");vkGetPhysicalDeviceMemoryProperties(physical,&memories);
        float priority=1;VkDeviceQueueCreateInfo queues{VK_STRUCTURE_TYPE_DEVICE_QUEUE_CREATE_INFO};queues.queueFamilyIndex=family;queues.queueCount=1;queues.pQueuePriorities=&priority;
        VkDeviceCreateInfo dc{VK_STRUCTURE_TYPE_DEVICE_CREATE_INFO};dc.queueCreateInfoCount=1;dc.pQueueCreateInfos=&queues;
#ifdef VK_EXT_memory_budget
        const char* memory_extension=VK_EXT_MEMORY_BUDGET_EXTENSION_NAME;
        if(props.apiVersion>=VK_API_VERSION_1_1){
            uint32_t extensions=0;vkcheck(vkEnumerateDeviceExtensionProperties(physical,nullptr,&extensions,nullptr),"Vulkan device extension inventory");
            VisibleAllocation registration;
            if(!registration.reserve(uint64_t(extensions)*sizeof(VkExtensionProperties),ceiling))
                throw Failure(AST_LIMIT,"Vulkan device extension inventory extent");
            auto entries=std::make_unique<VkExtensionProperties[]>(extensions);
            if(extensions)vkcheck(vkEnumerateDeviceExtensionProperties(physical,nullptr,&extensions,entries.get()),"Vulkan actual memory budget support");
            for(uint32_t i=0;i<extensions;++i)
                if(std::strcmp(entries[i].extensionName,memory_extension)==0){memory_budget=true;break;}
            if(memory_budget){dc.enabledExtensionCount=1;dc.ppEnabledExtensionNames=&memory_extension;}
        }
#endif
        vkcheck(vkCreateDevice(physical,&dc,&host_allocator,&device),"vkCreateDevice");vkGetDeviceQueue(device,family,0,&queue);
        std::array<VkDescriptorSetLayoutBinding,8> bindings{};for(uint32_t i=0;i<8;++i){bindings[i].binding=i;bindings[i].descriptorType=VK_DESCRIPTOR_TYPE_STORAGE_BUFFER;bindings[i].descriptorCount=1;bindings[i].stageFlags=VK_SHADER_STAGE_COMPUTE_BIT;}
        VkDescriptorSetLayoutCreateInfo dl{VK_STRUCTURE_TYPE_DESCRIPTOR_SET_LAYOUT_CREATE_INFO};dl.bindingCount=8;dl.pBindings=bindings.data();vkcheck(vkCreateDescriptorSetLayout(device,&dl,&host_allocator,&layout),"vkCreateDescriptorSetLayout");
        VkPushConstantRange range{VK_SHADER_STAGE_COMPUTE_BIT,0,8};VkPipelineLayoutCreateInfo pl{VK_STRUCTURE_TYPE_PIPELINE_LAYOUT_CREATE_INFO};pl.setLayoutCount=1;pl.pSetLayouts=&layout;pl.pushConstantRangeCount=1;pl.pPushConstantRanges=&range;
        vkcheck(vkCreatePipelineLayout(device,&pl,&host_allocator,&pipeline_layout),"vkCreatePipelineLayout");
        VkShaderModuleCreateInfo sm{VK_STRUCTURE_TYPE_SHADER_MODULE_CREATE_INFO};sm.codeSize=sizeof(asterion_tensor_spv);sm.pCode=asterion_tensor_spv;vkcheck(vkCreateShaderModule(device,&sm,&host_allocator,&shader),"vkCreateShaderModule");
        VkPipelineCacheCreateInfo pc{VK_STRUCTURE_TYPE_PIPELINE_CACHE_CREATE_INFO};
        // A bounded binary is reused only for this exact driver/device cache UUID.
        if(imported.size()>=32){uint32_t header[4];std::memcpy(header,imported.data(),16);if(header[0]>=32&&header[1]==VK_PIPELINE_CACHE_HEADER_VERSION_ONE&&header[2]==props.vendorID&&header[3]==props.deviceID&&std::memcmp(imported.data()+16,props.pipelineCacheUUID,VK_UUID_SIZE)==0){pc.initialDataSize=imported.size();pc.pInitialData=imported.data();}}
        vkcheck(vkCreatePipelineCache(device,&pc,&host_allocator,&cache),"vkCreatePipelineCache");imported.clear();
        VkComputePipelineCreateInfo cp{VK_STRUCTURE_TYPE_COMPUTE_PIPELINE_CREATE_INFO};cp.stage.sType=VK_STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO;cp.stage.stage=VK_SHADER_STAGE_COMPUTE_BIT;cp.stage.module=shader;cp.stage.pName="main";cp.layout=pipeline_layout;
        vkcheck(vkCreateComputePipelines(device,cache,1,&cp,&host_allocator,&pipeline),"vkCreateComputePipelines");
        VkDescriptorPoolSize size{VK_DESCRIPTOR_TYPE_STORAGE_BUFFER,8};VkDescriptorPoolCreateInfo pool{VK_STRUCTURE_TYPE_DESCRIPTOR_POOL_CREATE_INFO};pool.maxSets=1;pool.poolSizeCount=1;pool.pPoolSizes=&size;vkcheck(vkCreateDescriptorPool(device,&pool,&host_allocator,&descriptor_pool),"vkCreateDescriptorPool");
        VkDescriptorSetAllocateInfo da{VK_STRUCTURE_TYPE_DESCRIPTOR_SET_ALLOCATE_INFO};da.descriptorPool=descriptor_pool;da.descriptorSetCount=1;da.pSetLayouts=&layout;vkcheck(vkAllocateDescriptorSets(device,&da,&descriptors),"vkAllocateDescriptorSets");
        VkCommandPoolCreateInfo cmd{VK_STRUCTURE_TYPE_COMMAND_POOL_CREATE_INFO};cmd.flags=VK_COMMAND_POOL_CREATE_RESET_COMMAND_BUFFER_BIT;cmd.queueFamilyIndex=family;vkcheck(vkCreateCommandPool(device,&cmd,&host_allocator,&command_pool),"vkCreateCommandPool");
        VkCommandBufferAllocateInfo ca{VK_STRUCTURE_TYPE_COMMAND_BUFFER_ALLOCATE_INFO};ca.commandPool=command_pool;ca.level=VK_COMMAND_BUFFER_LEVEL_PRIMARY;ca.commandBufferCount=1;vkcheck(vkAllocateCommandBuffers(device,&ca,&commands),"vkAllocateCommandBuffers");
        VkFenceCreateInfo fi{VK_STRUCTURE_TYPE_FENCE_CREATE_INFO};vkcheck(vkCreateFence(device,&fi,&host_allocator,&fence),"vkCreateFence");
        }catch(...){reset();throw;}
    }
public:
    ~Vulkan(){reset();}
    void dispatch(const AstDispatchV1&r,AstReceiptV1&receipt){
        if(r.precision!=AST_F32)throw Failure(AST_UNSUPPORTED,"Vulkan kernel requires explicit float32 policy");
        if(!((r.operation>=1&&r.operation<=15)||(r.operation>=AST_LINEAR&&r.operation<=AST_BILINEAR)||r.operation==AST_ADAMW))throw Failure(AST_UNSUPPORTED,"no exact Vulkan operator lowering");
        if(r.output.count>UINT32_MAX)throw Failure(AST_UNSUPPORTED,"Vulkan tensor index requires admitted partition");
        if(busy){auto status=vkGetFenceStatus(device,fence);if(status==VK_NOT_READY)throw Failure(AST_UNAVAILABLE,"previous cancelled GPU slice still draining");vkcheck(status,"previous GPU fence");busy=false;}
        uint64_t begin_ns=nanos();start(r.maximum_bytes);
        // Driver-reported heap usage is an extra pressure gate, never a
        // substitute for explicit host/device byte ownership.
        if(memory_budget)for(uint32_t heap=0;heap<memories.memoryHeapCount;++heap)heap_admit(heap,0);
        // Explicit grant covers persistent arena plus all actual input/output buffers.
        if(allocated()>r.maximum_bytes)for(auto&b:buffers)destroy(b);
        std::array<uint32_t,144> metadata{};std::copy(r.params,r.params+32,metadata.begin());
        metadata[0]=r.operation;metadata[1]=r.stage;metadata[2]=r.argument;metadata[3]=uint32_t(r.output.count);metadata[4]=r.input_count;
        for(uint32_t i=0;i<6;++i){if(r.inputs[i].count>UINT32_MAX)throw Failure(AST_UNSUPPORTED,"Vulkan input needs a smaller admitted partition");metadata[5+i]=r.inputs[i].rank;metadata[12+i]=uint32_t(r.inputs[i].count);
            if(i<5)std::copy(r.inputs[i].dims,r.inputs[i].dims+16,metadata.begin()+32+i*16);}
        // Forward-shape metadata is provided by Rust for broadcast adjoints.
        if(r.stage!=AST_BACKWARD){metadata[18]=r.output.rank;std::copy(r.output.dims,r.output.dims+16,metadata.begin()+112);}
        else{metadata[18]=r.inputs[4].rank;std::copy(r.inputs[4].dims,r.inputs[4].dims+16,metadata.begin()+112);}
        std::memcpy(metadata.data()+128,r.scalars,64);
        for(uint32_t i=0;i<6;++i)allocation(buffers[i],r.inputs[i].count*4,r.maximum_bytes);
        allocation(buffers[6],r.output.count*4,r.maximum_bytes);allocation(buffers[7],sizeof(metadata),r.maximum_bytes);
        receipt.allocated_bytes=allocated();
        std::array<VkDescriptorBufferInfo,8> infos{};std::array<VkWriteDescriptorSet,8> writes{};
        for(uint32_t i=0;i<8;++i){infos[i]={buffers[i].handle,0,buffers[i].size};writes[i].sType=VK_STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET;writes[i].dstSet=descriptors;writes[i].dstBinding=i;writes[i].descriptorCount=1;writes[i].descriptorType=VK_DESCRIPTOR_TYPE_STORAGE_BUFFER;writes[i].pBufferInfo=&infos[i];}
        vkUpdateDescriptorSets(device,8,writes.data(),0,nullptr);receipt.prepare_ns=nanos()-begin_ns;begin_ns=nanos();
        float zero=0;for(uint32_t i=0;i<6;++i)upload(buffers[i],r.inputs[i].count?r.inputs[i].data:&zero,size_t(std::max<uint64_t>(1,r.inputs[i].count)*4),receipt);
        upload(buffers[7],metadata.data(),sizeof(metadata),receipt);receipt.upload_ns=nanos()-begin_ns;
        // Slice submissions to bound cancellation latency. Each output element
        // is independent; a partial result is never published as a full tensor.
        uint64_t deadline=checked_add(nanos(),r.timeout_ns);
        uint32_t max_elements=std::min<uint64_t>(uint64_t(props.limits.maxComputeWorkGroupCount[0])*64,65536);
        if(hot(thermal_status(),2))max_elements=std::min<uint32_t>(max_elements,8192);
        if(max_elements==0)throw Failure(AST_UNSUPPORTED,"Vulkan device exposes no usable compute dispatch extent");
        for(uint64_t base=0;base<r.output.count;base+=max_elements){cancelled(r);if(nanos()>deadline)throw Failure(AST_LIMIT,"Vulkan deadline reached at a safe output slice");
            uint32_t tile[2]={uint32_t(base),uint32_t(std::min<uint64_t>(max_elements,r.output.count-base))};
            vkcheck(vkResetCommandBuffer(commands,0),"vkResetCommandBuffer");VkCommandBufferBeginInfo begin{VK_STRUCTURE_TYPE_COMMAND_BUFFER_BEGIN_INFO};begin.flags=VK_COMMAND_BUFFER_USAGE_ONE_TIME_SUBMIT_BIT;vkcheck(vkBeginCommandBuffer(commands,&begin),"vkBeginCommandBuffer");
            VkMemoryBarrier before{VK_STRUCTURE_TYPE_MEMORY_BARRIER};before.srcAccessMask=VK_ACCESS_HOST_WRITE_BIT;before.dstAccessMask=VK_ACCESS_SHADER_READ_BIT;
            vkCmdPipelineBarrier(commands,VK_PIPELINE_STAGE_HOST_BIT,VK_PIPELINE_STAGE_COMPUTE_SHADER_BIT,0,1,&before,0,nullptr,0,nullptr);
            vkCmdBindPipeline(commands,VK_PIPELINE_BIND_POINT_COMPUTE,pipeline);vkCmdBindDescriptorSets(commands,VK_PIPELINE_BIND_POINT_COMPUTE,pipeline_layout,0,1,&descriptors,0,nullptr);
            vkCmdPushConstants(commands,pipeline_layout,VK_SHADER_STAGE_COMPUTE_BIT,0,8,tile);vkCmdDispatch(commands,(tile[1]+63)/64,1,1);
            VkMemoryBarrier after{VK_STRUCTURE_TYPE_MEMORY_BARRIER};after.srcAccessMask=VK_ACCESS_SHADER_WRITE_BIT;after.dstAccessMask=VK_ACCESS_HOST_READ_BIT;
            vkCmdPipelineBarrier(commands,VK_PIPELINE_STAGE_COMPUTE_SHADER_BIT,VK_PIPELINE_STAGE_HOST_BIT,0,1,&after,0,nullptr,0,nullptr);
            vkcheck(vkEndCommandBuffer(commands),"vkEndCommandBuffer");vkcheck(vkResetFences(device,1,&fence),"vkResetFences");
            VkSubmitInfo submit{VK_STRUCTURE_TYPE_SUBMIT_INFO};submit.commandBufferCount=1;submit.pCommandBuffers=&commands;begin_ns=nanos();vkcheck(vkQueueSubmit(queue,1,&submit,fence),"vkQueueSubmit");busy=true;
            // Allocate declared work across the exact submitted output range.
            // A cancellation before the fence cannot erase a queued slice.
            const uint64_t quotient=r.maximum_work/r.output.count,remainder=r.maximum_work%r.output.count;
            receipt.submitted_work+=quotient*tile[1]+(base<remainder?std::min<uint64_t>(tile[1],remainder-base):0);
            for(;;){auto status=vkWaitForFences(device,1,&fence,VK_TRUE,1000000);if(status==VK_SUCCESS){busy=false;break;}if(status!=VK_TIMEOUT)vkcheck(status,"vkWaitForFences");cancelled(r);if(nanos()>deadline)throw Failure(AST_LIMIT,"Vulkan submitted slice pending; result withheld");}
            receipt.execute_ns+=nanos()-begin_ns;
        }
        cancelled(r);begin_ns=nanos();if(!buffers[6].coherent){VkMappedMemoryRange range{VK_STRUCTURE_TYPE_MAPPED_MEMORY_RANGE};range.memory=buffers[6].memory;range.size=VK_WHOLE_SIZE;vkcheck(vkInvalidateMappedMemoryRanges(device,1,&range),"vkInvalidateMappedMemoryRanges");}
        std::memcpy(r.destination,buffers[6].mapped,size_t(r.output.count*4));receipt.transfer_bytes+=r.output.count*4;receipt.download_ns=nanos()-begin_ns;receipt.allocated_bytes=allocated();
        receipt.device_vendor=props.vendorID;receipt.device_id=props.deviceID;receipt.driver_version=props.driverVersion;
        static const char hex[]="0123456789abcdef";for(uint32_t i=0;i<VK_UUID_SIZE;++i){receipt.backend_build[2*i]=hex[props.pipelineCacheUUID[i]>>4];receipt.backend_build[2*i+1]=hex[props.pipelineCacheUUID[i]&15];}
    }
    int read(void*bytes,uint64_t capacity,uint64_t*written){if(!device||!cache)return AST_UNAVAILABLE;size_t n=0;vkcheck(vkGetPipelineCacheData(device,cache,&n,nullptr),"vkGetPipelineCacheData");*written=n;if(!bytes)return AST_OK;if(n>capacity)return AST_LIMIT;vkcheck(vkGetPipelineCacheData(device,cache,&n,bytes),"vkGetPipelineCacheData");*written=n;return AST_OK;}
    int write(const void*bytes,uint64_t n){if(device)return AST_INVALID;return imported.replace(bytes,n);}
    void trim(){imported.clear();if(busy){if(vkGetFenceStatus(device,fence)!=VK_SUCCESS)return;busy=false;}for(auto&b:buffers)destroy(b);}
};
thread_local std::unique_ptr<Vulkan,HostDelete<Vulkan>> vulkan;
int qnn_dispatch(const AstDispatchV1&,AstReceiptV1&);
int qnn_cache_read(void*,uint64_t,uint64_t*);
int qnn_cache_write(const void*,uint64_t);
void qnn_trim();
}
extern "C" int asterion_accel_dispatch_v1(const AstDispatchV1*request,AstReceiptV1*receipt){
    if(!request||!receipt)return AST_INVALID;std::memset(receipt,0,sizeof(*receipt));receipt->abi=AST_ACCEL_ABI;std::strncpy(receipt->driver_digest,ASTERION_ACCELERATION_CODE_DIGEST,sizeof(receipt->driver_digest)-1);ast::hardware_identity(receipt->hardware_identity,sizeof(receipt->hardware_identity));receipt->backend=request->backend;receipt->precision=request->precision;receipt->thermal_status=ast::thermal_status();receipt->process_rss_before=ast::process_rss();receipt->system_available_bytes=ast::available_memory();
    ast::VisibleDispatch visible(receipt);
    try{const auto&r=*request;if(r.abi!=1||r.input_count>6||!r.destination||!r.output.count||r.output.rank>16||r.timeout_ns==0)throw ast::Failure(AST_INVALID,"invalid numerical ABI request");
        for(auto&t:r.inputs){if(t.count&&!t.data)throw ast::Failure(AST_INVALID,"missing actual input buffer");if(t.rank>16||t.count>SIZE_MAX/4)throw ast::Failure(AST_LIMIT,"input buffer extent");}
        if(r.output.count>SIZE_MAX/4)throw ast::Failure(AST_LIMIT,"output extent");ast::cancelled(r);
        if(!visible.enter(r.maximum_bytes)){
            // Reclaim only disposable local caches. Pending driver work
            // keeps its real reservation even when no task can publish it.
            if(ast::vulkan)ast::vulkan->trim();ast::qnn_trim();
            if(!visible.enter(r.maximum_bytes))throw ast::Failure(AST_LIMIT,"combined live accelerator residency exceeds this grant");
        }
        if(r.backend==AST_BACKEND_VULKAN){if(!ast::vulkan)ast::vulkan=ast::make_host_unique<ast::Vulkan>();ast::vulkan->dispatch(r,*receipt);}
        else if(r.backend==AST_BACKEND_QNN_HTP){int status=ast::qnn_dispatch(r,*receipt);if(status!=AST_OK){receipt->process_rss_after=ast::process_rss();receipt->status=status;return status;}}
        else throw ast::Failure(AST_INVALID,"unknown actual accelerator");receipt->process_rss_after=ast::process_rss();receipt->status=AST_OK;return AST_OK;
    }catch(const ast::Failure&e){receipt->process_rss_after=ast::process_rss();receipt->status=e.status;std::strncpy(receipt->diagnostic,e.what(),sizeof(receipt->diagnostic)-1);return e.status;}
    catch(const std::bad_alloc&){receipt->process_rss_after=ast::process_rss();receipt->status=AST_LIMIT;return AST_LIMIT;}catch(const std::exception&e){receipt->process_rss_after=ast::process_rss();receipt->status=AST_UNAVAILABLE;std::strncpy(receipt->diagnostic,e.what(),sizeof(receipt->diagnostic)-1);return AST_UNAVAILABLE;}
}
extern "C" int asterion_accel_cache_read_v1(uint32_t backend,void*bytes,uint64_t capacity,uint64_t*written){try{if(!written)return AST_INVALID;if(backend==AST_BACKEND_QNN_HTP)return ast::qnn_cache_read(bytes,capacity,written);if(backend!=AST_BACKEND_VULKAN||!ast::vulkan)return AST_UNAVAILABLE;return ast::vulkan->read(bytes,capacity,written);}catch(...){return AST_UNAVAILABLE;}}
extern "C" int asterion_accel_cache_write_v1(uint32_t backend,const void*bytes,uint64_t length){try{if(!bytes&&length)return AST_INVALID;if(backend==AST_BACKEND_QNN_HTP)return ast::qnn_cache_write(bytes,length);if(backend!=AST_BACKEND_VULKAN)return AST_INVALID;if(!ast::vulkan)ast::vulkan=ast::make_host_unique<ast::Vulkan>();return ast::vulkan->write(bytes,length);}catch(...){return AST_UNAVAILABLE;}}
extern "C" void asterion_accel_trim_v1(){if(ast::vulkan)ast::vulkan->trim();ast::qnn_trim();}
extern "C" void asterion_accel_thermal_v1(uint32_t status){if(status<=6)ast::thermal.store(status);}
extern "C" uint32_t asterion_accel_thermal_status_v1(){return ast::thermal_status();}
extern "C" int asterion_accel_host_receipt_v1(AstReceiptV1*receipt){
    if(!receipt)return AST_INVALID;std::memset(receipt,0,sizeof(*receipt));receipt->abi=AST_ACCEL_ABI;receipt->backend=AST_BACKEND_CPU_NEON;receipt->precision=AST_F32;
    receipt->thermal_status=ast::thermal_status();receipt->process_rss_before=ast::process_rss();receipt->process_rss_after=receipt->process_rss_before;receipt->system_available_bytes=ast::available_memory();
    std::strncpy(receipt->driver_digest,ASTERION_ACCELERATION_CODE_DIGEST,sizeof(receipt->driver_digest)-1);ast::hardware_identity(receipt->hardware_identity,sizeof(receipt->hardware_identity));
#if defined(__aarch64__)
    receipt->status=AST_OK;return AST_OK;
#else
    receipt->status=AST_UNSUPPORTED;return AST_UNSUPPORTED;
#endif
}

extern "C" int asterion_accel_library_path_v1(const char*path){if(!path||path[0]!='/'||std::strchr(path,';')||std::strchr(path,'\n'))return AST_INVALID;
    // Android Context supplies this directory before first HTP use. It contains
    // only the SDK libraries packaged by the host; no arbitrary search path.
    return setenv("ADSP_LIBRARY_PATH",path,1)==0?AST_OK:AST_UNAVAILABLE;
}

extern "C" int asterion_accel_bind_process_memory_v1(void* owner,AstAcquireBytesFn acquire,AstReleaseBytesFn release){
    try{return ast::bind_visible_process(owner,acquire,release)?AST_OK:AST_INVALID;}catch(...){return AST_UNAVAILABLE;}
}

extern "C" int asterion_accel_system_memory_v1(uint64_t* available,uint64_t* total){
    if(!available||!total)return AST_INVALID;
    struct sysinfo info{};if(sysinfo(&info)!=0||!info.mem_unit)return AST_UNAVAILABLE;
    const auto unit=uint64_t(info.mem_unit),ram=uint64_t(info.totalram),free=uint64_t(info.freeram),buffers=uint64_t(info.bufferram);
    if(free>UINT64_MAX-buffers||free+buffers>UINT64_MAX/unit||ram>UINT64_MAX/unit)return AST_LIMIT;
    *available=(free+buffers)*unit;*total=ram*unit;return AST_OK;
}
