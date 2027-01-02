sketch parametric_plate
    units mm
    grid margin / 2
    param width = 8 cm
    param height = width / 2
    param margin = width / 10

    point A = origin
    point B = (width, 0)
    point C = (width, height)
    point D = (0, height)
    line Base = A -- B
    line Right = B -- C
    line Top = C -- D
    line Left = D -- A
    circle Hole

    constrain
        Hole.center = midpoint(A, C)
        Hole.diameter = width / 8

    render
        dimension Base.length below margin
        dimension Right.length right margin
        dimension Hole.diameter
        hatch Base angle 45 deg spacing margin / 4
