{-# LANGUAGE DataKinds, DependentTypes #-}
module LocalInstWorkerRuleFail where

import Data.Type.Equality ((:~:)(Refl))

class C a where
  m :: a -> Bool

instance C Bool where
  m x = x

{-# NOINLINE myWorker #-}
myWorker :: C a => Maybe a -> Bool
myWorker Nothing  = False
myWorker (Just x) = m x

{-# RULES "myWorker/bogus" forall (x :: Maybe Bool). myWorker x = True #-}

instance C a => C (Maybe a) where
  m = myWorker

bad :: m (Nothing :: Maybe Bool) :~: False
bad = Refl
