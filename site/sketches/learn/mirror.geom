sketch mirror
    point A, B, C
    line LeftEdge = A -- B
    line RightEdge = B -- C
    construction line Mirror = B --- origin_pt
    construction point origin_pt
    constrain
        origin_pt = origin
        B = (0, 18)
        A = (-15, 2)
        symmetric A C about Y
    render
        construction on
