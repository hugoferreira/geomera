sketch dimension_targets
    units mm
    point A, B, C, D
    line Edge = A -- B
    line Gauge = C -- D
    circle H
    constrain
        Edge = (0, 0) -- (12, 0)
        Gauge = (0, 6) -- (5, 6)
        H = (12, 6) radius 2
        prefer length Edge = 2*length Gauge+4
        prefer H.radius = 3
    render
        dimension length Edge below
        dimension length Gauge above
        dimension H.radius
