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
        distance O A along x_axis >= 1
        distance O B along y_axis >= 1
        Rim.transverse = 3
        Rim.conjugate = 2
        P.y = -2
        Q.y = 2
    render
        hatch Rim angle 0 spacing 0.25
