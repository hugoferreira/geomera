sketch clearance_bounds
    units mm
    param min_span = 12
    param max_span = 24
    point A, B, P
    line Rail = A -- B
    circle Hole
    constrain
        A = origin
        horizontal Rail
        Rail.length >= min_span
        Rail.length <= max_span
        P.x = 8
        left P of Rail
        Hole.center = P
        Hole.radius = 2
        gap(Rail, Hole, left) >= 3
        Rail.length = 18
        P.y = 5
    render
        dimensions on
