sketch cutting_plane
    units mm
    construction point Bottom, Top
    circle Rim, Bore
    constrain
        Rim = (0, 0) radius 18
        Bore = (0, 0) radius 9
        Bottom = (0, -22)
        Top = (0, 22)
    render
        cutline B Bottom Top left
        dimension Bore.diameter
