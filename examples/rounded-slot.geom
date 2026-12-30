sketch rounded_slot
    units mm
    point A, B, C, D
    construction point L, R
    line Top = A -- B
    line Bottom = C -- D
    arc Right = B -- C around R
    arc Left = A -- D around L
    constrain
        A = origin
        angle Top = 0
        length Top = 30
        D = (0, -10)
        angle Bottom = 180
        length Bottom = length Top
        L = midpoint(A, D)
        Right.sweep = 180
        Left.sweep = -180
        tangent Top Right right at B
    render
        dimensions on
