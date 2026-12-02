{-# OPTIONS_GHC -fplugin=ExprHoleFitPlugin
                -funclutter-valid-hole-fits
                -fmax-valid-hole-fits=2 #-}
module TestExprHolePlugin where

fRn :: [Int] -> [Int]
fRn xs = _rn_ok

fPs :: [Int] -> [Int]
fPs xs = _ps_ok

fSub :: [Bool] -> [Int]
fSub xs = _sub_hole

fRel :: Bool -> String
fRel b = show _rel_ct
