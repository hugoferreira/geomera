sketch no_grid_site
    grid 5
    point A, B
    line Edge = A -- B
    constrain
        A = origin
        horizontal Edge
        Edge.length = 7
        snap B
