sketch drafting_marks
    units mm
    construction point L, R, T, B
    circle Rim, Bore, Port
    constrain
        Rim = (0, 0) radius 18
        Bore = (0, 0) radius 9
        Port = (38, 0) radius 5
        L = (-22, 0)
        R = (22, 0)
        T = (0, 22)
        B = (0, -22)
    render
        centerline L R
        centerline T B
        centermark Port
