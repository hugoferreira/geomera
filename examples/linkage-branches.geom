sketch linkage_branches
    units mm
    point A, B, Joint
    line Base = A -- B
    line LeftArm = A -- Joint
    line RightArm = B -- Joint
    constrain
        fix Base = (0, 0) -- (30, 0)
        length LeftArm = 24
        length RightArm = length LeftArm
        prefer Joint.y = 18
    render
        dimension length Base
        dimension length LeftArm
