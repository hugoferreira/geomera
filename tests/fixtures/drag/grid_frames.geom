sketch grid_frames
    grid 0.5 square
    point A0, B, C0, D0
    line Base0 = A0 -- B
    line Rise0 = B -- C0
    line Top0 = C0 -- D0
    line Side0 = D0 -- A0
    circle Hole0
    point A1, B1, C1, D1
    line Base1 = A1 -- B1
    line Rise1 = B1 -- C1
    line Top1 = C1 -- D1
    line Side1 = D1 -- A1
    circle Hole1
    point A2, B2, C2, D2
    line Base2 = A2 -- B2
    line Rise2 = B2 -- C2
    line Top2 = C2 -- D2
    line Side2 = D2 -- A2
    circle Hole2
    point A3, B3, C3, D3
    line Base3 = A3 -- B3
    line Rise3 = B3 -- C3
    line Top3 = C3 -- D3
    line Side3 = D3 -- A3
    circle Hole3
    point A4, B4, C4, D4
    line Base4 = A4 -- B4
    line Rise4 = B4 -- C4
    line Top4 = C4 -- D4
    line Side4 = D4 -- A4
    circle Hole4
    constrain
        A0 = (0, 0)
        B.x = 10
        horizontal Base0
        vertical Rise0
        C0.y = 5
        horizontal Top0
        vertical Side0
        Hole0.center = midpoint(A0, C0)
        Hole0.radius = 1.25
        snap B, C0
        A1 = (30, 0)
        B1.x = 40
        horizontal Base1
        vertical Rise1
        C1.y = 5
        horizontal Top1
        vertical Side1
        Hole1.center = midpoint(A1, C1)
        Hole1.radius = 1.25
        snap B1, C1
        A2 = (60, 0)
        B2.x = 70
        horizontal Base2
        vertical Rise2
        C2.y = 5
        horizontal Top2
        vertical Side2
        Hole2.center = midpoint(A2, C2)
        Hole2.radius = 1.25
        snap B2, C2
        A3 = (90, 0)
        B3.x = 100
        horizontal Base3
        vertical Rise3
        C3.y = 5
        horizontal Top3
        vertical Side3
        Hole3.center = midpoint(A3, C3)
        Hole3.radius = 1.25
        snap B3, C3
        A4 = (120, 0)
        B4.x = 130
        horizontal Base4
        vertical Rise4
        C4.y = 5
        horizontal Top4
        vertical Side4
        Hole4.center = midpoint(A4, C4)
        Hole4.radius = 1.25
        snap B4, C4
    render
        hatch Base0 angle 25 spacing 1
        hatch Base1 angle 25 spacing 1
        hatch Base2 angle 25 spacing 1
        hatch Base3 angle 25 spacing 1
        hatch Base4 angle 25 spacing 1
