func AMean (values){
  AVFloat _n = 0.0
  AVFloat _summ = 0.0
  pick (values): curr {
    _n += 1.0
    _summ += std::float(curr)
  }
  return (_summ / _n)
}

func HMean (values){
  AVFloat _n = 0.0
  AVFloat _summ = 0.0
  pick (values): curr {
    _n += 1.0
    _summ += (1.0 / std::float(curr))
  }
  return (_n / _summ)
}

func GMean (values){
  AVFloat _n = 0.0
  AVFloat _summ = 1.0
  pick (values): curr {
    _n += 1.0
    _summ *= std::float(curr)
  }
  return ()
}



AVInt std::main(){
  out (GMean([5, 4, 5, 2, 7]))
  return 0
}