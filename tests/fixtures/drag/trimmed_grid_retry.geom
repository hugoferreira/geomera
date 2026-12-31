sketch trimmed_grid_panels
    units mm
    grid 0.5 square
    param handle_x = -1
    point Gate, Mate
    construction line Tie = Gate -- Mate
    point A0, B, C0, D0, P0, Q0, M0
    construction spline Guide0 = controls A0, B, C0, D0
    spline Rim0 = Guide0 from P0 to Q0
    line Chord0 = Q0 -- P0
    point A1, B1, C1, D1, P1, Q1, M1
    construction spline Guide1 = controls A1, B1, C1, D1
    spline Rim1 = Guide1 from P1 to Q1
    line Chord1 = Q1 -- P1
    point A2, B2, C2, D2, P2, Q2, M2
    construction spline Guide2 = controls A2, B2, C2, D2
    spline Rim2 = Guide2 from P2 to Q2
    line Chord2 = Q2 -- P2
    point A3, B3, C3, D3, P3, Q3, M3
    construction spline Guide3 = controls A3, B3, C3, D3
    spline Rim3 = Guide3 from P3 to Q3
    line Chord3 = Q3 -- P3
    point A4, B4, C4, D4, P4, Q4, M4
    construction spline Guide4 = controls A4, B4, C4, D4
    spline Rim4 = Guide4 from P4 to Q4
    line Chord4 = Q4 -- P4
    constrain
        A0 = (-4, 0)
        B.x = handle_x
        B.y = 5.6
        C0 = (1, 4)
        D0 = (4, 0)
        on P0 Guide0 at 0.125
        on Q0 Guide0 at 0.875
        M0 = midpoint(P0, Q0)
        A1 = (7, 0)
        B1 = (10, 4)
        C1 = (12, 4)
        D1 = (15, 0)
        on P1 Guide1 at 0.125
        on Q1 Guide1 at 0.875
        M1 = midpoint(P1, Q1)
        A2 = (18, 0)
        B2 = (21, 4)
        C2 = (23, 4)
        D2 = (26, 0)
        on P2 Guide2 at 0.125
        on Q2 Guide2 at 0.875
        M2 = midpoint(P2, Q2)
        A3 = (29, 0)
        B3 = (32, 4)
        C3 = (34, 4)
        D3 = (37, 0)
        on P3 Guide3 at 0.125
        on Q3 Guide3 at 0.875
        M3 = midpoint(P3, Q3)
        A4 = (40, 0)
        B4 = (43, 4)
        C4 = (45, 4)
        D4 = (48, 0)
        on P4 Guide4 at 0.125
        on Q4 Guide4 at 0.875
        M4 = midpoint(P4, Q4)
        Gate.x = 0
        Mate.x = 1
        horizontal Tie
        distance M0 Gate along y_axis >= 0.01
        prefer Gate.y = 0
        snap Gate, Mate
    render
        hatch Rim0 angle 18 spacing 0.5
        hatch Rim1 angle 18 spacing 0.5
        hatch Rim2 angle 18 spacing 0.5
        hatch Rim3 angle 18 spacing 0.5
        hatch Rim4 angle 18 spacing 0.5
