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
        angle(X, AB) = 0
        angle(AB, BC) = -quarter
        parallel AB CD
        parallel BC DA
        AB.length = width
        BC.length = depth
        Hole.center = midpoint(A, C)
        Hole.diameter = bore
    render
        dimension AB.length below
        dimension BC.length right
        dimension Hole.diameter
