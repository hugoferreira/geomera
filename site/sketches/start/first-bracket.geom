sketch first_bracket
    units mm
    param width = 60 mm
    param depth = width/2
    param bore = width/6
    point A, B, C, D
    line AB = A -- B
    line BC = B -- C
    line CD = C -- D
    line DA = D -- A
    circle Hole
    constrain
        A = origin
        angle(X, AB) = 0
        AB.length = width
        angle(AB, BC) = -90
        BC.length = depth
        parallel AB CD
        parallel BC DA
        Hole.center = midpoint(A, C)
        Hole.diameter = bore
    render
        dimension AB.length below
        dimension BC.length right
        dimension Hole.diameter
