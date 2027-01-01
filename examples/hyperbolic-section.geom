sketch hyperbolic_section
    units mm
    point O, A, B, P, Q
    hyperbola Rim = O axes A B from P to Q
    line Chord = Q -- P
    reference material = area Rim
    reference outline = perimeter Rim
    constrain
        O = origin
        A.y = 0
        projection O A along X >= 1
        projection O B along Y >= 1
        Rim.transverse = 3
        Rim.conjugate = 2
        P.y = -2
        Q.y = 2
    render
        hatch Rim angle 0 spacing 0.25
