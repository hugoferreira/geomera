sketch oblique_bore
    units mm
    point O, A, B
    ellipse Bore = O axes A B
    circle Hole
    reference material = area Bore
    constrain
        O = origin
        horizontal O A
        projection O A along X >= 1
        projection O B along Y >= 1
        Bore.major = 4
        Bore.minor = 2
        Hole.center = Bore.center
        Hole.radius = 1
    render
        dimension Bore.major below
        dimension Bore.minor right
        hatch Bore angle 0 spacing 0.5
