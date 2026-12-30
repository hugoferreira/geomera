sketch section
    point A, B, C, D, E, F, G, H
    line Base = A -- B
    line Right = B -- C
    line Top = C -- D
    line Inlet = D -- E
    line Recess = E -- F
    line Outlet = F -- G
    line Lip = G -- H
    line Left = H -- A
    circle Bore, Island
    constrain
        A = (0, 0)
        B = (28, 0)
        C = (28, 20)
        D = (20, 20)
        E = (20, 14)
        F = (12, 14)
        G = (12, 20)
        H = (0, 20)
        fix Bore = (8, 8) radius 4
        fix Island = (8, 8) radius 1
    render
        hatch Base
        dimension length Base below
