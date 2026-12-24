#include <metal_stdlib>
#include <simd/simd.h>

using namespace metal;

struct Out
{
    float4 split;
};

struct ps_y_out
{
    float _entryPointOutput [[color(0)]];
};

struct ps_y_in
{
    float2 i_uv [[user(locn0)]];
};

fragment ps_y_out ps_y(ps_y_in in [[stage_in]], constant Out& _36 [[buffer(1)]], texture2d<float> imgA [[texture(0)]], texture2d<float> imgB [[texture(1)]], sampler mip [[sampler(1)]])
{
    ps_y_out out = {};
    out._entryPointOutput = (16.0 + (219.0 * dot(select(imgA.sample(mip, in.i_uv, level(_36.split.y)).xyz, imgB.sample(mip, in.i_uv, level(_36.split.y)).xyz, bool3(in.i_uv.x < _36.split.x)), float3(0.2125999927520751953125, 0.715200006961822509765625, 0.072200000286102294921875)))) * 0.0039215688593685626983642578125;
    return out;
}

