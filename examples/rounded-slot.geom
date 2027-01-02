sketch rounded_slot
    units mm
    point A, B, C, D
    construction point L, R
    line Top = A -- B
    line Bottom = C -- D
    arc Right = C -- B around R
    arc Left = A -- D around L
    constrain
        A = origin
        angle(X, Top) = 0
        Top.length = 30
        D = (0, -10)
        angle(X, Bottom) = 180
        Bottom.length = Top.length
        L = midpoint(A, D)
        R = midpoint(B, C)
        tangent Top Right right at B
    render
        dimensions on
