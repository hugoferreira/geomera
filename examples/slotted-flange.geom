sketch slotted_flange
    units mm
    point A, B, C, D, E, F, G, H
    construction point L, R, U, V
    line Base = A -- B
    line Top = C -- D
    arc Right = B -- C around R
    arc Left = D -- A around L
    line SlotBase = E -- F
    line SlotTop = G -- H
    arc SlotRight = F -- G around V
    arc SlotLeft = H -- E around U
    construction line Center = L --- R
    circle MountL, MountR
    constrain
        fix Base = (0, 0) -- (62, 0)
        fix Top = (62, 42) -- (0, 42)
        Right.sweep = -180
        Left.sweep = -180
        fix SlotBase = (26, 16) -- (36, 16)
        fix SlotTop = (36, 26) -- (26, 26)
        SlotRight.sweep = -180
        SlotLeft.sweep = -180
        MountL.center = (8, 21)
        MountR.center = (54, 21)
        MountL.diameter = 12
        MountR.diameter = MountL.diameter
    render
        construction on
        hatch Base angle 45 spacing 2.5
        dimension length Top above
        dimension length SlotBase below
        dimension Left.radius
        dimension Right.radius
        dimension MountL.diameter
        dimension MountR.diameter
