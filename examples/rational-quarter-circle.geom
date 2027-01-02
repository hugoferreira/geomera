sketch rational_quarter_circle
    units mm
    param w = 0.7071067811865476
    point O, A, B, C, P
    spline Rim = controls A, B, C degree 2 weights 1, w, 1 knots 0, 0, 0, 1, 1, 1
    line Base = O -- A
    line Side = C -- O
    reference material = area(Rim)
    reference outline = perimeter(Rim)
    constrain
        O = origin
        A = (2, 0)
        B = (2, 2)
        C = (0, 2)
        on P Rim at 0.5
    render
        hatch Rim angle 0 spacing 0.25
