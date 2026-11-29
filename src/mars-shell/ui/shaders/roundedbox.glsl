float cornerPower(float radius, vec2 halfSize)
{
    float fullness = radius / max(min(halfSize.x, halfSize.y), 1e-4);
    return mix(CORNER_POWER, 2.0, smoothstep(CORNER_CIRCLE_FROM, 1.0, fullness));
}

float cornerDistance(vec2 fromCornerCentre, float radius, float power)
{
    float norm = pow(pow(fromCornerCentre.x, power) + pow(fromCornerCentre.y, power), 1.0 / power);
    vec2 slope = pow(fromCornerCentre / max(norm, 1e-4), vec2(power - 1.0));
    float stretch = mix(1.0, length(slope), min(norm / max(radius, 1e-4), 1.0));
    return (norm - radius) / stretch;
}

float roundedBox(vec2 p, vec2 centre, vec2 halfSize, float radius)
{
    vec2 q = abs(p - centre) - halfSize + radius;
    float power = cornerPower(radius, halfSize);
    return cornerDistance(max(q, 0.0), radius, power) + min(max(q.x, q.y), 0.0);
}

float circularBox(vec2 p, vec2 centre, vec2 halfSize, float radius)
{
    vec2 q = abs(p - centre) - halfSize + radius;
    return length(max(q, 0.0)) - radius + min(max(q.x, q.y), 0.0);
}

float edgeCover(float distance)
{
    return clamp(0.5 - distance, 0.0, 1.0);
}

float screenEdgeCover(float distance)
{
    return clamp(0.5 - distance / max(fwidth(distance), 1e-4), 0.0, 1.0);
}
