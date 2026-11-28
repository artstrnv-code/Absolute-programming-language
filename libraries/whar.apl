# структура датасета
struct dlib {
  List facts_name = []
  List facts_res = []
  List rules = []
  List judgements = []
}
# объект
dlib dataset = dlib()

func AVStr whar.add_fact(AVStr cause, AVStr effect){
  std::add(dataset.facts_name, cause)
  std::add(dataset.facts_res, effect)
  return "sucsess"
}

func AVStr whar.rule(AVStr rule){
  
}
   
func AVStr  whar.set_new(){
  pick (dataset.facts_name): curr1 {
    pick (dataset.facts_res): curr2 {
      if curr1 == curr2 {
        
      }
    }
  }
}