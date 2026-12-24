#include <metal_stdlib>
#include <simd/simd.h>

using namespace metal;

struct Out
{
    float4 split;
};

struct ps_uv_out
{
    float2 _entryPointOutput [[color(0)]];
};

struct ps_uv_in
{
    float2 i_uv [[user(locn0)]];
};

fragment ps_uv_out ps_uv(ps_uv_in in [[stage_in]], constant Out& _36 [[buffer(1)]], texture2d<float> imgA [[texture(0)]], texture2d<float> imgB [[texture(1)]], sampler mip [[sampler(1)]])
{
    ps_uv_out out = {};
    float3 _190 = select(imgA.sample(mip, in.i_uv, level(_36.split.y)).xyz, imgB.sample(mip, in.i_uv, level(_36.split.y)).xyz, bool3(in.i_uv.x < _36.split.x));
    float _145 = dot(_190, float3(0.2125999927520751953125, 0.715200006961822509765625, 0.072200000286102294921875));
    out._entryPointOutput = (float2(128.0) + (float2((_190.z - _145) * 0.538909256458282470703125, (_190.x - _145) * 0.635001242160797119140625) * 224.0)) * float2(0.0039215688593685626983642578125);
    return out;
}

