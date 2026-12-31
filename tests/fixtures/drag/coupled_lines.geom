sketch drag_coupled_lines
    point A, B, C, D
    line Base = A -- B
    line Rise = B -- C
    line Top = C -- D
    line Side = D -- A
    reference material = area Base
    constrain
        A = origin
        B = (4, 0)
        C.y = 3
        perpendicular Base Rise
        parallel Base Top
        parallel Side Rise
        distance A D along y_axis >= 1
        length Side >= 1
    render
        hatch Base angle 35 spacing 0.2
