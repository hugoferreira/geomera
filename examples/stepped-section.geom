sketch stepped_section
    units mm
    point A, B, C, D, E, F, G, H, I, J, K, L
    construction point AxisStart, AxisEnd
    line Shoulder = A -- B
    line Step = B -- C
    line Base = C -- D
    line End = D -- E
    line Top = E -- F
    line Lip = F -- G
    line Neck = G -- H
    line EntryTop = H -- I
    line BoreTop = I -- J
    line BoreEnd = J -- K
    line BoreBase = K -- L
    line EntryBase = L -- A
    constrain
        A = (0, -13)
        B = (20, -13)
        C = (20, -20)
        D = (42, -20)
        E = (42, 20)
        F = (20, 20)
        G = (20, 13)
        H = (0, 13)
        I = (0, 5)
        J = (37, 5)
        K = (37, -5)
        L = (0, -5)
        AxisStart = (-4, 0)
        AxisEnd = (46, 0)
    render
        hatch Base angle 45 spacing 2.4
        centerline AxisStart AxisEnd
        dimension diameter A H along y_axis left 12
        dimension diameter D E right 11
        dimension distance A D along x_axis below 16
