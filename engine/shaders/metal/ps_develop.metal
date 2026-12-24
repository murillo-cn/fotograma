#pragma clang diagnostic ignored "-Wmissing-prototypes"
#pragma clang diagnostic ignored "-Wmissing-braces"

#include <metal_stdlib>
#include <simd/simd.h>

using namespace metal;

template<typename T, size_t Num>
struct spvUnsafeArray
{
    T elements[Num ? Num : 1];
    
    thread T& operator [] (size_t pos) thread
    {
        return elements[pos];
    }
    constexpr const thread T& operator [] (size_t pos) const thread
    {
        return elements[pos];
    }
    
    device T& operator [] (size_t pos) device
    {
        return elements[pos];
    }
    constexpr const device T& operator [] (size_t pos) const device
    {
        return elements[pos];
    }
    
    constexpr const constant T& operator [] (size_t pos) const constant
    {
        return elements[pos];
    }
    
    threadgroup T& operator [] (size_t pos) threadgroup
    {
        return elements[pos];
    }
    constexpr const threadgroup T& operator [] (size_t pos) const threadgroup
    {
        return elements[pos];
    }
};

struct Params
{
    float4 geo0;
    float4 geo1;
    float4 srcTexel;
    float4 yuv;
    float4 matrixK;
    float4 mode;
    float4 light;
    float4 tone;
    float4 zones;
    float4 detail;
    float4 lut;
    float4 misc;
    float4 hsl[8];
};

constant float3 _3635 = {};

constant spvUnsafeArray<float, 9> _624 = spvUnsafeArray<float, 9>({ 0.0, 30.0, 60.0, 120.0, 180.0, 240.0, 275.0, 320.0, 360.0 });
constant spvUnsafeArray<float2, 12> _808 = spvUnsafeArray<float2, 12>({ float2(1.0, 0.0), float2(-1.0, 0.0), float2(0.0, 1.0), float2(0.0, -1.0), float2(1.0), float2(-1.0, 1.0), float2(1.0, -1.0), float2(-1.0), float2(2.0, 0.0), float2(-2.0, 0.0), float2(0.0, 2.0), float2(0.0, -2.0) });

struct ps_develop_out
{
    float4 _entryPointOutput [[color(0)]];
};

struct ps_develop_in
{
    float2 i_uv [[user(locn0)]];
};

fragment ps_develop_out ps_develop(ps_develop_in in [[stage_in]], constant Params& _658 [[buffer(0)]], texture2d<float> texY [[texture(0)]], texture2d<float> texC [[texture(1)]], texture2d<float> curves [[texture(2)]], texture3d<float> lutTech [[texture(3)]], texture3d<float> lutLook [[texture(4)]], sampler linearClamp [[sampler(0)]], float4 gl_FragCoord [[position]])
{
    ps_develop_out out = {};
    float4 _3614;
    do
    {
        float2 _1679 = in.i_uv - float2(0.5);
        float2 _1696 = float2(dot(_1679, _658.geo0.xy) + _658.geo0.z, dot(_1679, _658.geo1.xy) + _658.geo1.z);
        if (any(_1696 < float2(0.0)) || any(_1696 > float2(1.0)))
        {
            _3614 = float4(0.0, 0.0, 0.0, 1.0);
            break;
        }
        bool _1708 = _658.mode.z > 0.5;
        float3 _3527;
        if ((!_1708) && ((_658.detail.x > 0.0) || (_658.detail.y > 0.0)))
        {
            float4 _2342 = texY.sample(linearClamp, _1696, level(0.0));
            float _2343 = _2342.x;
            float2 _2138 = float2(texC.sample(linearClamp, _1696, level(0.0)).xy);
            float _3523;
            float2 _3526;
            if (_658.detail.y > 0.0)
            {
                float _2149 = 0.01200000010430812835693359375 + (0.0500000007450580596923828125 * _658.detail.y);
                float _3519;
                float _3520;
                float2 _3521;
                float _3522;
                _3522 = 1.0;
                _3521 = _2138;
                _3520 = 1.0;
                _3519 = _2343;
                for (int _3518 = 0; _3518 < 12; )
                {
                    float4 _2350 = texY.sample(linearClamp, (_1696 + (_808[_3518] * _658.srcTexel.xy)), level(0.0));
                    float _2351 = _2350.x;
                    float _2169 = (_2351 - _2343) / _2149;
                    float _2182 = (exp(((-_2169) * _2169) * 0.5) * ((_3518 < 8) ? 0.800000011920928955078125 : 0.449999988079071044921875)) * _658.detail.y;
                    float2 _2207 = float2(texC.sample(linearClamp, (_1696 + ((_808[_3518] * _658.srcTexel.zw) * 1.5)), level(0.0)).xy);
                    float2 _2214 = (_2207 - _2138) / float2(_2149 * 1.5);
                    float _2223 = exp(dot(_2214, _2214) * (-0.5)) * _658.detail.y;
                    _3522 += _2223;
                    _3521 += (_2207 * _2223);
                    _3520 += _2182;
                    _3519 += (_2351 * _2182);
                    _3518++;
                    continue;
                }
                _3526 = _3521 / float2(_3522);
                _3523 = _3519 / _3520;
            }
            else
            {
                _3526 = _2138;
                _3523 = _2343;
            }
            float _3524;
            if (_658.detail.x > 0.0)
            {
                float _2314 = _3523 - (((((((texY.sample(linearClamp, (_1696 + float2(_658.srcTexel.x, 0.0)), level(0.0)).x + texY.sample(linearClamp, (_1696 - float2(_658.srcTexel.x, 0.0)), level(0.0)).x) + texY.sample(linearClamp, (_1696 + float2(0.0, _658.srcTexel.y)), level(0.0)).x) + texY.sample(linearClamp, (_1696 - float2(0.0, _658.srcTexel.y)), level(0.0)).x) * 2.0) + (((texY.sample(linearClamp, (_1696 + _658.srcTexel.xy), level(0.0)).x + texY.sample(linearClamp, (_1696 - _658.srcTexel.xy), level(0.0)).x) + texY.sample(linearClamp, (_1696 + float2(_658.srcTexel.x, -_658.srcTexel.y)), level(0.0)).x) + texY.sample(linearClamp, (_1696 + float2(-_658.srcTexel.x, _658.srcTexel.y)), level(0.0)).x)) + (_3523 * 4.0)) * 0.0625);
                _3524 = _3523 + fast::clamp(((sign(_2314) * fast::max(abs(_2314) - 0.00200000009499490261077880859375, 0.0)) * _658.detail.x) * 2.5, -0.0900000035762786865234375, 0.0900000035762786865234375);
            }
            else
            {
                _3524 = _3523;
            }
            _3527 = float3(_3524, _3526);
        }
        else
        {
            _3527 = float3(texY.sample(linearClamp, _1696, level(0.0)).x, texC.sample(linearClamp, _1696, level(0.0)).xy);
        }
        float _2432 = (_3527.x - _658.yuv.x) * _658.yuv.y;
        float2 _2441 = (_3527.yz - float2(_658.yuv.z)) * _658.yuv.w;
        float _2457 = _2432 + ((2.0 * (1.0 - _658.matrixK.x)) * _2441.y);
        float _2465 = _2432 + ((2.0 * (1.0 - _658.matrixK.y)) * _2441.x);
        float _2477 = ((_2432 - (_658.matrixK.x * _2457)) - (_658.matrixK.y * _2465)) / ((1.0 - _658.matrixK.x) - _658.matrixK.y);
        float3 _2479 = float3(_2457, _2477, _2465);
        float3 _3557;
        float _3560;
        if ((_658.mode.y > 0.5) && (!_1708))
        {
            float3 _2501 = fast::clamp(_2479, float3(0.0), float3(1.0)) * (_658.lut.y - 1.0);
            float3 _2507 = fast::min(floor(_2501), float3(_658.lut.y - 2.0));
            float3 _2510 = _2501 - _2507;
            int3 _2512 = int3(_2507);
            int3 _3532;
            int3 _3537;
            float _3542;
            float _3547;
            float _3552;
            if (_2510.x > _2510.y)
            {
                bool _2555 = _2510.y > _2510.z;
                int3 _3533;
                float _3543;
                float _3548;
                float _3553;
                if (_2555)
                {
                    _3553 = _2510.z;
                    _3548 = _2510.y;
                    _3543 = _2510.x;
                    _3533 = int3(1, 0, 0);
                }
                else
                {
                    bool _2568 = _2510.x > _2510.z;
                    float _3544;
                    float _3549;
                    if (_2568)
                    {
                        _3549 = _2510.z;
                        _3544 = _2510.x;
                    }
                    else
                    {
                        _3549 = _2510.x;
                        _3544 = _2510.z;
                    }
                    _3553 = _2510.y;
                    _3548 = _3549;
                    _3543 = _3544;
                    _3533 = select(int3(0, 0, 1), int3(1, 0, 0), bool3(_2568));
                }
                _3552 = _3553;
                _3547 = _3548;
                _3542 = _3543;
                _3537 = select(int3(1, 0, 1), int3(1, 1, 0), bool3(_2555));
                _3532 = _3533;
            }
            else
            {
                bool _2590 = _2510.z > _2510.y;
                int3 _3540;
                float _3545;
                float _3550;
                float _3555;
                if (_2590)
                {
                    _3555 = _2510.x;
                    _3550 = _2510.y;
                    _3545 = _2510.z;
                    _3540 = int3(0, 1, 1);
                }
                else
                {
                    bool _2603 = _2510.z > _2510.x;
                    float _3551;
                    float _3556;
                    if (_2603)
                    {
                        _3556 = _2510.x;
                        _3551 = _2510.z;
                    }
                    else
                    {
                        _3556 = _2510.z;
                        _3551 = _2510.x;
                    }
                    _3555 = _3556;
                    _3550 = _3551;
                    _3545 = _2510.y;
                    _3540 = select(int3(1, 1, 0), int3(0, 1, 1), bool3(_2603));
                }
                _3552 = _3555;
                _3547 = _3550;
                _3542 = _3545;
                _3537 = _3540;
                _3532 = select(int3(0, 1, 0), int3(0, 0, 1), bool3(_2590));
            }
            float3 _2678 = (((lutTech.read(uint3(int4(_2512, 0).xyz), 0).xyz * (1.0 - _3542)) + (lutTech.read(uint3(int4(_2512 + _3532, 0).xyz), 0).xyz * (_3542 - _3547))) + (lutTech.read(uint3(int4(_2512 + _3537, 0).xyz), 0).xyz * (_3547 - _3552))) + (lutTech.read(uint3(int4(_2512 + int3(1), 0).xyz), 0).xyz * _3552);
            _3560 = 1.0;
            _3557 = sign(_2678) * pow(abs(_2678) + float3(9.9999999600419720025001879548654e-13), float3(2.400000095367431640625));
        }
        else
        {
            float3 _3558;
            float _3566;
            if ((_658.mode.x > 0.5) && (_658.matrixK.z > 0.5))
            {
                bool _1763 = _658.matrixK.z < 1.5;
                float3 _3531;
                if (_1763)
                {
                    float3 _2698 = fast::max(_2479, float3(0.0));
                    float3 _2703 = (_2698 * _2698) * float3(0.3333333432674407958984375);
                    float3 _2713 = (exp((_2698 - float3(0.559910714626312255859375)) * float3(5.591816425323486328125)) + float3(0.28466892242431640625)) * float3(0.083333335816860198974609375);
                    float3 _2738 = float3((_2698.x <= 0.5) ? _2703.x : _2713.x, (_2698.y <= 0.5) ? _2703.y : _2713.y, (_2698.z <= 0.5) ? _2703.z : _2713.z);
                    _3531 = (_2738 * pow(fast::max(dot(_2738, float3(0.2626999914646148681640625, 0.677999973297119140625, 0.0593000017106533050537109375)), 9.9999999747524270787835121154785e-07), 0.20000000298023223876953125)) * float3(4.92368316650390625);
                }
                else
                {
                    float _3528;
                    do
                    {
                        if (_2457 >= 0.2085553109645843505859375)
                        {
                            _3528 = exp2((_2457 - 0.693369448184967041015625) * 11.69525051116943359375) - 0.00964052043855190277099609375;
                            break;
                        }
                        _3528 = (_2457 > 0.0) ? (sqrt(_2457 * 0.0211474113166332244873046875) + (-0.0564108788967132568359375)) : (-0.0564108788967132568359375);
                        break;
                    } while(false);
                    float _3529;
                    do
                    {
                        if (_2477 >= 0.2085553109645843505859375)
                        {
                            _3529 = exp2((_2477 - 0.693369448184967041015625) * 11.69525051116943359375) - 0.00964052043855190277099609375;
                            break;
                        }
                        _3529 = (_2477 > 0.0) ? (sqrt(_2477 * 0.0211474113166332244873046875) + (-0.0564108788967132568359375)) : (-0.0564108788967132568359375);
                        break;
                    } while(false);
                    float _3530;
                    do
                    {
                        if (_2465 >= 0.2085553109645843505859375)
                        {
                            _3530 = exp2((_2465 - 0.693369448184967041015625) * 11.69525051116943359375) - 0.00964052043855190277099609375;
                            break;
                        }
                        _3530 = (_2465 > 0.0) ? (sqrt(_2465 * 0.0211474113166332244873046875) + (-0.0564108788967132568359375)) : (-0.0564108788967132568359375);
                        break;
                    } while(false);
                    _3531 = float3(_3528, _3529, _3530);
                }
                float3 _3559;
                if (_658.matrixK.w > 0.5)
                {
                    _3559 = float3(dot(_3531, float3(1.66049098968505859375, -0.5876410007476806640625, -0.072849996387958526611328125)), dot(_3531, float3(-0.12454999983310699462890625, 1.1328999996185302734375, -0.00834899954497814178466796875)), dot(_3531, float3(-0.01815100014209747314453125, -0.100579001009464263916015625, 1.11872994899749755859375)));
                }
                else
                {
                    _3559 = _3531;
                }
                _3566 = _1763 ? 4.9200000762939453125 : 12.0;
                _3558 = _3559;
            }
            else
            {
                _3566 = 1.0;
                _3558 = sign(_2479) * pow(abs(_2479) + float3(9.9999999600419720025001879548654e-13), float3(2.400000095367431640625));
            }
            _3560 = _3566;
            _3557 = _3558;
        }
        float3 _3569;
        float _3571;
        if (!_1708)
        {
            float3 _1813 = exp2(float3(_658.light.y * 0.60000002384185791015625, _658.light.z * (-0.449999988079071044921875), _658.light.y * (-0.60000002384185791015625)) + (float3(_658.light.z, 0.0, _658.light.z) * 0.1500000059604644775390625));
            float _1821 = exp2(_658.light.x);
            float _3572;
            if (_3560 > 1.0)
            {
                _3572 = fast::max(_3560 * _1821, 1.0);
            }
            else
            {
                _3572 = _3560;
            }
            _3571 = _3572;
            _3569 = _3557 * ((_1813 / float3(dot(_1813, float3(0.2125999927520751953125, 0.715200006961822509765625, 0.072200000286102294921875)))) * _1821);
        }
        else
        {
            _3571 = _3560;
            _3569 = _3557;
        }
        float3 _3573;
        do
        {
            float _2861 = fast::max(fast::max(_3569.x, _3569.y), _3569.z);
            if ((_2861 <= 0.699999988079071044921875) || (_3571 <= 1.0))
            {
                _3573 = _3569;
                break;
            }
            float _2875 = fast::min((_2861 - 0.699999988079071044921875) / (_3571 - 0.699999988079071044921875), 1.0);
            float _2878 = 0.300000011920928955078125 / (_3571 - 1.0);
            float _2888 = 0.699999988079071044921875 + (((0.300000011920928955078125 * _2875) * (1.0 + _2878)) / (_2875 + _2878));
            _3573 = mix(_3569 * (_2888 / _2861), float3(_2888), float3((0.3499999940395355224609375 * _2875) * _2875));
            break;
        } while(false);
        float3 _2916 = sign(_3573) * pow(abs(_3573) + float3(9.9999999600419720025001879548654e-13), float3(0.4166666567325592041015625));
        float3 _3608;
        if (!_1708)
        {
            float _1861 = _658.zones.w * (-0.119999997317790985107421875);
            float3 _1874 = (((((_2916 - float3(0.435000002384185791015625)) * exp2(_658.light.w)) + float3(0.435000002384185791015625)) + float3(_658.tone.x * 0.25)) - float3(_1861)) / float3((1.0 - (_658.zones.z * 0.180000007152557373046875)) - _1861);
            float _1877 = fast::clamp(dot(_1874, float3(0.2125999927520751953125, 0.715200006961822509765625, 0.072200000286102294921875)), 0.0, 1.0);
            float3 _1916 = _1874 + float3(((((_658.zones.y > 0.0) ? (_658.zones.y * 2.0) : _658.zones.y) * _1877) * pow(1.0 - _1877, 3.0)) + ((((((_658.zones.x < 0.0) ? (_658.zones.x * 2.0) : _658.zones.x) * _1877) * _1877) * _1877) * (1.0 - _1877)));
            float3 _2928 = sign(_1916) * pow(abs(_1916) + float3(9.9999999600419720025001879548654e-13), float3(1.0 / _658.tone.w));
            float3 _3574;
            if (_658.lut.w > 0.5)
            {
                float3 _1934 = ((fast::clamp(_2928, float3(0.0), float3(1.0)) * 1023.0) + float3(0.5)) * float3(0.0009765625);
                _3574 = float3(curves.sample(linearClamp, float2(_1934.x, 0.5), level(0.0)).x, curves.sample(linearClamp, float2(_1934.y, 0.5), level(0.0)).y, curves.sample(linearClamp, float2(_1934.z, 0.5), level(0.0)).z);
            }
            else
            {
                _3574 = _2928;
            }
            float3 _3581;
            if (_658.misc.z > 0.5)
            {
                float3 _2946 = fast::max(_3574, float3(0.0));
                float _3050 = fast::max(fast::max(_2946.x, _2946.y), _2946.z);
                float _3061 = _3050 - fast::min(fast::min(_2946.x, _2946.y), _2946.z);
                float _3577;
                if (_3061 > 9.9999997473787516355514526367188e-06)
                {
                    float _3575;
                    if (_3050 == _2946.x)
                    {
                        _3575 = (_2946.y - _2946.z) / _3061;
                    }
                    else
                    {
                        float _3576;
                        if (_3050 == _2946.y)
                        {
                            _3576 = 2.0 + ((_2946.z - _2946.x) / _3061);
                        }
                        else
                        {
                            _3576 = 4.0 + ((_2946.x - _2946.y) / _3061);
                        }
                        _3575 = _3576;
                    }
                    _3577 = fract((_3575 * 0.16666667163372039794921875) + 1.0);
                }
                else
                {
                    _3577 = 0.0;
                }
                float _3113 = (_3050 > 9.9999997473787516355514526367188e-06) ? (_3061 / _3050) : 0.0;
                float _2950 = _3577 * 360.0;
                float3 _3580;
                _3580 = float3(0.0);
                float3 _3616;
                for (int _3578 = 0; _3578 < 8; _3580 = _3616, _3578++)
                {
                    int _2960 = _3578 + 1;
                    if ((_2950 >= _624[_3578]) && (_2950 < _624[_2960]))
                    {
                        _3616 = mix(_658.hsl[_3578].xyz, _658.hsl[(_3578 + 1) % 8].xyz, float3(smoothstep(0.0, 1.0, (_2950 - _624[_3578]) / (_624[_2960] - _624[_3578]))));
                    }
                    else
                    {
                        _3616 = _3580;
                    }
                }
                float _2999 = smoothstep(0.0199999995529651641845703125, 0.25, _3113);
                float3 _3444;
                _3444.x = fract((_3577 + ((_3580.x * _2999) * 0.083333335816860198974609375)) + 1.0);
                float3 _3139 = mix(float3(1.0), fast::clamp(abs((fract(_3444.xxx + float3(1.0, 0.666666686534881591796875, 0.3333333432674407958984375)) * 6.0) - float3(3.0)) - float3(1.0), float3(0.0), float3(1.0)), float3(fast::clamp(_3113 * (1.0 + (_3580.y * _2999)), 0.0, 1.0))) * _3050;
                _3581 = _3139 * (1.0 + (((_3580.z * _2999) * 0.5) * (1.0 - (dot(_3139, float3(0.2125999927520751953125, 0.715200006961822509765625, 0.072200000286102294921875)) * 0.5))));
            }
            else
            {
                _3581 = _3574;
            }
            float _1969 = dot(_3581, float3(0.2125999927520751953125, 0.715200006961822509765625, 0.072200000286102294921875));
            float _1977 = fast::max(fast::max(_3581.x, _3581.y), _3581.z);
            float3 _2009 = float3(_1969) + (((_3581 - float3(_1969)) * _658.tone.y) * (1.0 + (_658.tone.z * (1.0 - fast::clamp((_1977 - fast::min(fast::min(_3581.x, _3581.y), _3581.z)) / fast::max(_1977, 0.001000000047497451305389404296875), 0.0, 1.0)))));
            float3 _3607;
            if (_658.lut.x > 0.0)
            {
                float3 _3161 = fast::clamp(_2009, float3(0.0), float3(1.0)) * (_658.lut.z - 1.0);
                float3 _3167 = fast::min(floor(_3161), float3(_658.lut.z - 2.0));
                float3 _3170 = _3161 - _3167;
                int3 _3172 = int3(_3167);
                int3 _3582;
                int3 _3587;
                float _3592;
                float _3597;
                float _3602;
                if (_3170.x > _3170.y)
                {
                    bool _3215 = _3170.y > _3170.z;
                    int3 _3583;
                    float _3593;
                    float _3598;
                    float _3603;
                    if (_3215)
                    {
                        _3603 = _3170.z;
                        _3598 = _3170.y;
                        _3593 = _3170.x;
                        _3583 = int3(1, 0, 0);
                    }
                    else
                    {
                        bool _3228 = _3170.x > _3170.z;
                        float _3594;
                        float _3599;
                        if (_3228)
                        {
                            _3599 = _3170.z;
                            _3594 = _3170.x;
                        }
                        else
                        {
                            _3599 = _3170.x;
                            _3594 = _3170.z;
                        }
                        _3603 = _3170.y;
                        _3598 = _3599;
                        _3593 = _3594;
                        _3583 = select(int3(0, 0, 1), int3(1, 0, 0), bool3(_3228));
                    }
                    _3602 = _3603;
                    _3597 = _3598;
                    _3592 = _3593;
                    _3587 = select(int3(1, 0, 1), int3(1, 1, 0), bool3(_3215));
                    _3582 = _3583;
                }
                else
                {
                    bool _3250 = _3170.z > _3170.y;
                    int3 _3590;
                    float _3595;
                    float _3600;
                    float _3605;
                    if (_3250)
                    {
                        _3605 = _3170.x;
                        _3600 = _3170.y;
                        _3595 = _3170.z;
                        _3590 = int3(0, 1, 1);
                    }
                    else
                    {
                        bool _3263 = _3170.z > _3170.x;
                        float _3601;
                        float _3606;
                        if (_3263)
                        {
                            _3606 = _3170.x;
                            _3601 = _3170.z;
                        }
                        else
                        {
                            _3606 = _3170.z;
                            _3601 = _3170.x;
                        }
                        _3605 = _3606;
                        _3600 = _3601;
                        _3595 = _3170.y;
                        _3590 = select(int3(1, 1, 0), int3(0, 1, 1), bool3(_3263));
                    }
                    _3602 = _3605;
                    _3597 = _3600;
                    _3592 = _3595;
                    _3587 = _3590;
                    _3582 = select(int3(0, 1, 0), int3(0, 0, 1), bool3(_3250));
                }
                _3607 = mix(_2009, (((lutLook.read(uint3(int4(_3172, 0).xyz), 0).xyz * (1.0 - _3592)) + (lutLook.read(uint3(int4(_3172 + _3582, 0).xyz), 0).xyz * (_3592 - _3597))) + (lutLook.read(uint3(int4(_3172 + _3587, 0).xyz), 0).xyz * (_3597 - _3602))) + (lutLook.read(uint3(int4(_3172 + int3(1), 0).xyz), 0).xyz * _3602), float3(_658.lut.x));
            }
            else
            {
                _3607 = _2009;
            }
            float3 _3609;
            if (_658.detail.z != 0.0)
            {
                _3609 = _3607 * (1.0 - (_658.detail.z * smoothstep(1.0 - fast::max(_658.detail.w, 0.0500000007450580596923828125), 1.0499999523162841796875, length(((_1679 * float2(_658.mode.w, 1.0)) / float2(length(float2(_658.mode.w, 1.0)))) * 2.0))));
            }
            else
            {
                _3609 = _3607;
            }
            _3608 = _3609;
        }
        else
        {
            _3608 = _2916;
        }
        float3 _3610;
        if (_658.misc.x > 0.5)
        {
            _3610 = _3608 + float3(((fract(sin(dot(gl_FragCoord.xy, float2(12.98980045318603515625, 78.233001708984375)) + _658.misc.y) * 43758.546875) + fract(sin(dot(gl_FragCoord.xy + float2(17.299999237060546875), float2(12.98980045318603515625, 78.233001708984375)) + _658.misc.y) * 43758.546875)) - 1.0) * 0.0039215688593685626983642578125);
        }
        else
        {
            _3610 = _3608;
        }
        _3614 = float4(fast::clamp(_3610, float3(0.0), float3(1.0)), 1.0);
        break;
    } while(false);
    out._entryPointOutput = _3614;
    return out;
}

