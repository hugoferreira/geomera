sketch arc_sweep
    units mm
    point O, A, B
    line StartRay = O -- A
    line EndRay = O -- B
    arc Rim = A -- B around O
    constrain
        O = origin
        angle(X, StartRay) = 0
        StartRay.length = 18
        Rim.sweep = 235
    render
        dimension Rim.sweep
        dimension angle(StartRay, EndRay)
