module Provider (Plain(..)) where

data Plain a = Plain { field :: a, spare :: Bool }
