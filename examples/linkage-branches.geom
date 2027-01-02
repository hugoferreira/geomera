sketch linkage_branches
    units mm
    point A, B, Joint
    line Base = A -- B
    line LeftArm = A -- Joint
    line RightArm = B -- Joint
    constrain
        Base = (0, 0) -- (30, 0)
        LeftArm.length = 24
        RightArm.length = LeftArm.length
        prefer Joint.y = 18
    render
        dimension Base.length
        dimension LeftArm.length
