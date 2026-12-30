sketch parabolic_reflector
    units mm
    point V, F, P, Q
    parabola Reflector = V focus F from P to Q
    line Chord = Q -- P
    reference material = area Reflector
    reference outline = perimeter Reflector
    constrain
        V = origin
        F.x = 0
        distance V F along y_axis >= 0.5
        Reflector.focal = 1
        P.x = -2
        Q.x = 2
    render
        hatch Reflector angle 0 spacing 0.2
