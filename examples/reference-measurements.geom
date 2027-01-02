sketch reference_measurements
    units mm
    reference span = Base.length
    reference material = area(Base)
    reference boundary = perimeter(Base)
    point A, B, C, D
    line Base = A -- B
    line Right = B -- C
    line Top = C -- D
    line Left = D -- A
    circle Bore
    constrain
        A = origin
        B = (30, 0)
        C = (30, 16)
        D = (0, 16)
        Bore = (15, 8) radius 4
    render
        dimension (span) below
        hatch Base spacing 2
