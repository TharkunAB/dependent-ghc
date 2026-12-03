# The type parser produces a right-associated tree for this chain.
print('''{-# LANGUAGE EmptyDataDecls, TypeOperators #-}
module LeftAssociativeTypeChain where

import Data.Type.Equality ((:~:)(Refl))

data a :<: b
infixl 5 :<:

leftAssociated :: (Int :<: Bool :<: Char) :~: ((Int :<: Bool) :<: Char)
leftAssociated = Refl

type Chain = Int''')
for _ in range(512):
    print('    :<: Int')
