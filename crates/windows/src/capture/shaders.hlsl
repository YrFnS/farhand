// Everything here counts in whole pixels, so nothing is ever blurred.

Texture2D<float4> picture : register(t0);
Texture2D<float4> over : register(t1);
Texture2D<float4> flip : register(t2);

cbuffer Place : register(b0) {
    int4 column;
    int4 row;
    float4 white;
};

// One triangle that covers the whole viewport.
float4 cover(uint corner : SV_VertexID) : SV_Position {
    float2 at = float2(corner == 1 ? 3 : -1, corner == 2 ? -3 : 1);
    return float4(at, 0, 1);
}

// The picture as people see it. `column` and `row` say which pixel each one
// comes from: a * x + b * y + c.
float3 seen(float4 at) {
    int3 here = int3(int2(at.xy), 1);
    int2 there = int2(dot(here, column.xyz), dot(here, row.xyz));
    return picture.Load(int3(there, 0)).rgb;
}

float4 turned(float4 at : SV_Position) : SV_Target {
    return float4(seen(at), 1);
}

// The same from an HDR screen, which comes as amounts of light. `white.x` is
// how much of it plain white has. What is brighter gets as bright as can be
// without another hue. The last step is sRGB's own curve.
float4 dimmed(float4 at : SV_Position) : SV_Target {
    float3 light = max(seen(at) / white.x, 0);
    light /= max(1, max(light.r, max(light.g, light.b)));
    float3 dark = light * 12.92;
    float3 bright = 1.055 * pow(light, 1 / 2.4) - 0.055;
    return float4(light <= 0.0031308 ? dark : bright, 1);
}

// The pointer laid over the picture: some colour, and then some bits flipped.
// The pointer's own corner is at `column.x`, `row.x`.
float4 pointed(float4 at : SV_Position) : SV_Target {
    int2 here = int2(at.xy);
    int3 there = int3(here - int2(column.x, row.x), 0);
    float4 colour = over.Load(there);
    float3 mixed = lerp(picture.Load(int3(here, 0)).rgb, colour.rgb, colour.a);
    uint3 bits = uint3(round(mixed * 255)) ^ uint3(round(flip.Load(there).rgb * 255));
    return float4(float3(bits) / 255, 1);
}
