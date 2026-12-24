#include <metal_stdlib>
#include <simd/simd.h>

using namespace metal;

struct vs_main_out
{
    float2 _entryPointOutput_uv [[user(locn0)]];
    float4 gl_Position [[position]];
};

vertex vs_main_out vs_main(uint gl_VertexIndex [[vertex_id]])
{
    vs_main_out out = {};
    float2 _105 = float2(float((gl_VertexIndex << uint(1)) & 2u), float(gl_VertexIndex & 2u));
    out.gl_Position = float4((_105 * float2(2.0, -2.0)) + float2(-1.0, 1.0), 0.0, 1.0);
    out._entryPointOutput_uv = _105;
    return out;
}

