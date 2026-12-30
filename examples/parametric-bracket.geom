sketch parametric_bracket
    param depth = width/2
    param bore = width/6
    param quarter = 90 deg
    param width = 6 cm
    point A, B, C, D
    line AB = A -- B
    line BC = B -- C
    line CD = C -- D
    line DA = D -- A
    circle Hole
    constrain
        A = origin
        angle AB = 0
        angle AB BC = -quarter
        parallel AB CD
        parallel BC DA
        length AB = width
        length BC = depth
        Hole.center = midpoint(A, C)
        Hole.diameter = bore
    render
        dimension length AB below
        dimension length BC right
        dimension Hole.diameter
