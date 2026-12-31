clear
     set   more off
sysuse   auto ,clear

   * Compare vehicle prices and fuel economy by origin.
local   price_label     "Price (thousands of USD)"
        gen  double   price_k=price/  1000
 label variable price_k    "`price_label'"

local measures   price_k mpg      weight
      foreach  var of local measures {
quietly    summarize `var' ,detail
		   display as text    "`var' median = "  as result %9.2f   r(p50)
  }

       /*
 Some cars have no repair record. Show them in the table
              and keep them in the price model.
   */
generate  byte poor_repair= rep78<=2   if !missing(rep78)
     tabulate foreign   poor_repair,row    missing       // Include the missing category

      twoway      ///
(scatter  price_k mpg if foreign==0 ,mcolor(navy)   msymbol(Oh))     ///
		  (scatter price_k   mpg if   foreign == 1, mcolor(maroon) msymbol(Th)) ///
  (lfit  price_k mpg,lcolor(black)    lpattern(dash)) ,   ///
title("Price and fuel economy") ///
                    xtitle("Miles per gallon")    ytitle("`price_label'")       ///
   legend(order(1 "Domestic"   2 "Foreign" 3 "Pooled fit")   rows(1)) ///
	     note(`"Data from Stata's "auto" example"')    ///
 name(price_mpg,replace)

* Allow the slope to vary by origin, controlling for weight.
          regress   price_k c.mpg##i.foreign      ///
weight ,vce(robust)
   quietly margins    foreign,at(mpg=(15(5)35))

#delimit ;
        marginsplot  ,
recast(line)
		    title("Predicted price by origin")
 ytitle("`price_label'")
              name(predicted_price,replace)
   ;
#delimit cr

* Leave the last string open to trigger ST001.
  display  "Unclosed sample string
