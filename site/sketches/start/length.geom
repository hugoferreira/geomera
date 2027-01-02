sketch first_bracket
    units mm
    point A, B
    line AB = A -- B
    constrain
        A = origin
        angle(X, AB) = 0
        AB.length = 60
